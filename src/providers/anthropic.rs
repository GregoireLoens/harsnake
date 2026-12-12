use std::collections::BTreeMap;

use async_trait::async_trait;
use futures_util::StreamExt;
use reqwest::Client;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{
    Provider, ProviderRequest, ProviderResponse, ToolSpec, anthropic_endpoint, apply_auth_headers,
    take_sse_event,
};
use crate::auth::ResolvedAuth;
use crate::config::{ModelConfig, ThinkingFormat};
use crate::error::{ProviderError, ProviderErrorKind};
use crate::events::{AgentEvent, EventSink};
use crate::messages::{FinishReason, Message, Role, ToolCall, Usage};

pub struct AnthropicProvider {
    base_url: String,
    auth: ResolvedAuth,
    model: ModelConfig,
    client: Client,
}

impl AnthropicProvider {
    pub fn new(base_url: String, auth: ResolvedAuth, model: ModelConfig) -> Self {
        Self {
            base_url,
            auth,
            model,
            client: Client::new(),
        }
    }

    fn request_body(&self, req: &ProviderRequest) -> Value {
        let system = req
            .messages
            .iter()
            .filter(|m| m.role == Role::System)
            .map(|m| m.text.clone())
            .collect::<Vec<_>>()
            .join("\n\n");
        let messages = anthropic_messages(&req.messages);
        let mut body = json!({
            "model": req.model.model,
            "max_tokens": req.max_output_tokens,
            "messages": messages,
            "stream": true,
        });
        if !system.is_empty() {
            body["system"] = json!(system);
        }
        if req.purpose == super::RequestPurpose::Chat && !req.tools.is_empty() {
            body["tools"] = Value::Array(req.tools.iter().map(tool_to_anthropic).collect());
        }
        if req.thinking != "off" {
            match req.model.effective_format() {
                ThinkingFormat::AnthropicAdaptive => {
                    body["thinking"] = json!({"type": "adaptive"});
                    if let Some(effort) = req.model.provider_value(&req.thinking) {
                        body["output_config"] = json!({"effort": effort});
                    }
                }
                ThinkingFormat::AnthropicBudget => {
                    if let Some(budget) = req.model.thinking_budget(&req.thinking) {
                        body["thinking"] = json!({"type": "enabled", "budget_tokens": budget});
                    }
                }
                _ => {
                    if let Some(budget) = req.model.thinking_budget(&req.thinking) {
                        body["thinking"] = json!({"type": "enabled", "budget_tokens": budget});
                    }
                }
            }
        }
        body
    }
}

fn tool_to_anthropic(tool: &ToolSpec) -> Value {
    json!({
        "name": tool.name,
        "description": tool.description,
        "input_schema": tool.input_schema,
    })
}

fn anthropic_messages(messages: &[Message]) -> Vec<Value> {
    let mut out = Vec::new();
    let mut pending_tool_results: Vec<Value> = Vec::new();
    for message in messages {
        match message.role {
            Role::System => {}
            Role::Tool => {
                let result = message.tool_result.as_ref();
                pending_tool_results.push(json!({
                    "type": "tool_result",
                    "tool_use_id": message.tool_call_id.clone().unwrap_or_default(),
                    "content": result.map(|r| r.content.clone()).unwrap_or_else(|| message.text.clone()),
                    "is_error": result.map(|r| r.is_error).unwrap_or(false),
                }));
            }
            _ => {
                if !pending_tool_results.is_empty() {
                    out.push(json!({"role": "user", "content": std::mem::take(&mut pending_tool_results)}));
                }
                match message.role {
                    Role::User => out.push(json!({"role": "user", "content": message.text})),
                    Role::Assistant => {
                        let mut content = Vec::new();
                        if !message.thinking.is_empty() {
                            if let Some(signature) = &message.thinking_signature {
                                content.push(json!({
                                    "type": "thinking",
                                    "thinking": message.thinking,
                                    "signature": signature,
                                }));
                            }
                        }
                        if !message.text.is_empty() {
                            content.push(json!({"type": "text", "text": message.text}));
                        }
                        for call in &message.tool_calls {
                            content.push(json!({
                                "type": "tool_use",
                                "id": call.id,
                                "name": call.name,
                                "input": call.arguments,
                            }));
                        }
                        if !content.is_empty() {
                            out.push(json!({"role": "assistant", "content": content}));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if !pending_tool_results.is_empty() {
        out.push(json!({"role": "user", "content": pending_tool_results}));
    }
    out
}

#[derive(Default)]
struct Acc {
    id: Option<String>,
    name: Option<String>,
    arguments: String,
}

#[async_trait]
impl Provider for AnthropicProvider {
    async fn stream(
        &self,
        request: ProviderRequest,
        sink: &dyn EventSink,
        cancel: &CancellationToken,
    ) -> Result<ProviderResponse, ProviderError> {
        let url = anthropic_endpoint(&self.base_url);
        let body = self.request_body(&request);
        let mut builder = self
            .client
            .post(&url)
            .header("content-type", "application/json")
            .header("accept", "text/event-stream")
            .header("anthropic-version", "2023-06-01")
            .json(&body);
        builder = apply_auth_headers(builder, &self.auth, "x-api-key");
        for (name, value) in &self.model.headers {
            builder = builder.header(name, value);
        }
        let response = builder.send().await.map_err(map_reqwest_error)?;
        let status = response.status();
        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            return Err(super::openai::map_http_error(status.as_u16(), &text));
        }

        let message_id = format!("msg_{}", ulid::Ulid::new());
        let mut buffer = String::new();
        let mut text = String::new();
        let mut thinking = String::new();
        let mut signature = None;
        let mut provider_items = Vec::new();
        let mut usage = Usage::default();
        let mut finish = FinishReason::Stop;
        let mut calls: BTreeMap<usize, Acc> = BTreeMap::new();
        let mut stream = response.bytes_stream();

        loop {
            let item = tokio::select! {
                _ = cancel.cancelled() => return Err(ProviderError::new(ProviderErrorKind::Cancelled, "cancelled")),
                item = stream.next() => item,
            };
            let Some(item) = item else { break };
            let bytes =
                item.map_err(|e| ProviderError::new(ProviderErrorKind::Transient, e.to_string()))?;
            buffer.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(data) = take_sse_event(&mut buffer) {
                let value: Value = match serde_json::from_str(&data) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                match value.get("type").and_then(Value::as_str).unwrap_or("") {
                    "message_start" => {
                        if let Some(u) = value
                            .get("message")
                            .and_then(|m| m.get("usage"))
                            .and_then(|u| u.as_object())
                        {
                            usage.input =
                                u.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
                        }
                    }
                    "content_block_start" => {
                        let index =
                            value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                        let block = value.get("content_block").cloned().unwrap_or_default();
                        match block.get("type").and_then(Value::as_str).unwrap_or("") {
                            "tool_use" => {
                                let acc = calls.entry(index).or_default();
                                acc.id =
                                    block.get("id").and_then(Value::as_str).map(str::to_string);
                                acc.name = block
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .map(str::to_string);
                            }
                            "redacted_thinking" => provider_items.push(block),
                            _ => {}
                        }
                    }
                    "content_block_delta" => {
                        let index =
                            value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                        let delta = value.get("delta").cloned().unwrap_or_default();
                        match delta.get("type").and_then(Value::as_str).unwrap_or("") {
                            "text_delta" => {
                                if let Some(piece) = delta.get("text").and_then(Value::as_str) {
                                    text.push_str(piece);
                                    sink.emit(AgentEvent::Text {
                                        text: piece.to_string(),
                                        message_id: message_id.clone(),
                                    });
                                }
                            }
                            "thinking_delta" => {
                                if let Some(piece) = delta.get("thinking").and_then(Value::as_str) {
                                    thinking.push_str(piece);
                                    sink.emit(AgentEvent::Thinking {
                                        text: piece.to_string(),
                                        message_id: message_id.clone(),
                                    });
                                }
                            }
                            "signature_delta" => {
                                if let Some(piece) = delta.get("signature").and_then(Value::as_str)
                                {
                                    signature.get_or_insert_with(String::new).push_str(piece);
                                }
                            }
                            "input_json_delta" => {
                                if let Some(piece) =
                                    delta.get("partial_json").and_then(Value::as_str)
                                {
                                    calls.entry(index).or_default().arguments.push_str(piece);
                                }
                            }
                            _ => {}
                        }
                    }
                    "message_delta" => {
                        if let Some(reason) = value
                            .get("delta")
                            .and_then(|d| d.get("stop_reason"))
                            .and_then(Value::as_str)
                        {
                            finish = match reason {
                                "max_tokens" => FinishReason::Length,
                                "tool_use" => FinishReason::ToolCalls,
                                "refusal" => FinishReason::Refusal,
                                _ => FinishReason::Stop,
                            };
                        }
                        if let Some(u) = value.get("usage").and_then(|u| u.as_object()) {
                            usage.output = u
                                .get("output_tokens")
                                .and_then(Value::as_u64)
                                .unwrap_or(usage.output);
                        }
                    }
                    "error" => {
                        let msg = value
                            .get("error")
                            .and_then(|e| e.get("message"))
                            .and_then(Value::as_str)
                            .unwrap_or("anthropic error");
                        return Err(super::openai::map_http_error(400, msg));
                    }
                    _ => {}
                }
            }
        }

        let tool_calls = calls
            .into_values()
            .filter_map(|acc| {
                let name = acc.name?;
                let arguments = serde_json::from_str(&acc.arguments).unwrap_or(Value::Null);
                Some(ToolCall {
                    id: acc
                        .id
                        .unwrap_or_else(|| format!("call_{}", ulid::Ulid::new())),
                    name,
                    arguments,
                })
            })
            .collect::<Vec<_>>();
        if !tool_calls.is_empty() {
            finish = FinishReason::ToolCalls;
        }
        usage.total = usage.input + usage.output;
        Ok(ProviderResponse {
            text,
            thinking,
            thinking_signature: signature,
            provider_items,
            tool_calls,
            finish_reason: finish,
            usage,
        })
    }
}

fn map_reqwest_error(error: reqwest::Error) -> ProviderError {
    if error.is_timeout() || error.is_connect() {
        ProviderError::new(ProviderErrorKind::Transient, error.to_string())
    } else {
        ProviderError::new(ProviderErrorKind::Other, error.to_string())
    }
}
