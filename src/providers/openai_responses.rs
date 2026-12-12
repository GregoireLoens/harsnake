use std::collections::BTreeMap;

use async_trait::async_trait;
use futures_util::StreamExt;
use reqwest::Client;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{
    Provider, ProviderRequest, ProviderResponse, ToolSpec, apply_auth_headers,
    openai_responses_endpoint, take_sse_event,
};
use crate::auth::ResolvedAuth;
use crate::config::ModelConfig;
use crate::error::{ProviderError, ProviderErrorKind};
use crate::events::{AgentEvent, EventSink};
use crate::messages::{FinishReason, Message, Role, ToolCall, Usage};

pub struct OpenAiResponsesProvider {
    base_url: String,
    auth: ResolvedAuth,
    model: ModelConfig,
    client: Client,
}

impl OpenAiResponsesProvider {
    pub fn new(base_url: String, auth: ResolvedAuth, model: ModelConfig) -> Self {
        Self {
            base_url,
            auth,
            model,
            client: Client::new(),
        }
    }

    fn request_body(&self, req: &ProviderRequest) -> Value {
        let instructions = req
            .messages
            .iter()
            .filter(|m| m.role == Role::System)
            .map(|m| m.text.clone())
            .collect::<Vec<_>>()
            .join("\n\n");
        let input = responses_input(&req.messages);
        let mut body = json!({
            "model": req.model.model,
            "input": input,
            "stream": true,
            "max_output_tokens": req.max_output_tokens,
        });
        if !instructions.is_empty() {
            body["instructions"] = json!(instructions);
        }
        if req.purpose == super::RequestPurpose::Chat && !req.tools.is_empty() {
            body["tools"] = Value::Array(req.tools.iter().map(tool_to_responses).collect());
        }
        let thinking = req.thinking != "off";
        if thinking {
            if let Some(effort) = req.model.provider_value(&req.thinking) {
                body["reasoning"] = json!({"effort": effort, "summary": "auto"});
            }
            body["include"] = json!(["reasoning.encrypted_content"]);
        }
        body
    }
}

fn tool_to_responses(tool: &ToolSpec) -> Value {
    json!({
        "type": "function",
        "name": tool.name,
        "description": tool.description,
        "parameters": tool.input_schema,
    })
}

fn responses_input(messages: &[Message]) -> Vec<Value> {
    let mut items = Vec::new();
    for message in messages {
        match message.role {
            Role::System => {}
            Role::User => items.push(json!({
                "role": "user",
                "content": [{"type": "input_text", "text": message.text}]
            })),
            Role::Assistant => {
                for item in &message.provider_items {
                    items.push(item.clone());
                }
                if !message.text.is_empty() {
                    items.push(json!({
                        "role": "assistant",
                        "content": [{"type": "output_text", "text": message.text}]
                    }));
                }
                for call in &message.tool_calls {
                    items.push(json!({
                        "type": "function_call",
                        "call_id": call.id,
                        "name": call.name,
                        "arguments": call.arguments.to_string(),
                    }));
                }
            }
            Role::Tool => items.push(json!({
                "type": "function_call_output",
                "call_id": message.tool_call_id.clone().unwrap_or_default(),
                "output": message.text,
            })),
        }
    }
    items
}

#[derive(Default)]
struct Acc {
    call_id: Option<String>,
    name: Option<String>,
    arguments: String,
}

#[async_trait]
impl Provider for OpenAiResponsesProvider {
    async fn stream(
        &self,
        request: ProviderRequest,
        sink: &dyn EventSink,
        cancel: &CancellationToken,
    ) -> Result<ProviderResponse, ProviderError> {
        let url = openai_responses_endpoint(&self.base_url);
        let body = self.request_body(&request);
        let mut builder = self
            .client
            .post(&url)
            .header("content-type", "application/json")
            .header("accept", "text/event-stream")
            .json(&body);
        builder = apply_auth_headers(builder, &self.auth, "authorization");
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
        let mut usage = Usage::default();
        let mut finish = FinishReason::Stop;
        let mut calls: BTreeMap<usize, Acc> = BTreeMap::new();
        let mut reasoning_items: BTreeMap<String, Value> = BTreeMap::new();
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
                if data.trim() == "[DONE]" {
                    continue;
                }
                let value: Value = match serde_json::from_str(&data) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                if let Some(err) = value.get("error") {
                    let msg = err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("provider error");
                    return Err(super::openai::map_http_error(400, msg));
                }
                match value.get("type").and_then(Value::as_str).unwrap_or("") {
                    "response.output_text.delta" => {
                        if let Some(delta) = value.get("delta").and_then(Value::as_str) {
                            if !delta.is_empty() {
                                text.push_str(delta);
                                sink.emit(AgentEvent::Text {
                                    text: delta.to_string(),
                                    message_id: message_id.clone(),
                                });
                            }
                        }
                    }
                    "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                        if let Some(delta) = value.get("delta").and_then(Value::as_str) {
                            if !delta.is_empty() {
                                thinking.push_str(delta);
                                sink.emit(AgentEvent::Thinking {
                                    text: delta.to_string(),
                                    message_id: message_id.clone(),
                                });
                            }
                        }
                    }
                    "response.output_item.added" | "response.output_item.done" => {
                        let Some(item) = value.get("item") else {
                            continue;
                        };
                        let index = value
                            .get("output_index")
                            .and_then(Value::as_u64)
                            .unwrap_or(0) as usize;
                        match item.get("type").and_then(Value::as_str).unwrap_or("") {
                            "function_call" => {
                                let acc = calls.entry(index).or_default();
                                if let Some(call_id) =
                                    item.get("call_id").or_else(|| item.get("id"))
                                {
                                    if let Some(call_id) = call_id.as_str() {
                                        acc.call_id = Some(call_id.to_string());
                                    }
                                }
                                if let Some(name) = item.get("name").and_then(Value::as_str) {
                                    acc.name = Some(name.to_string());
                                }
                                if let Some(arguments) =
                                    item.get("arguments").and_then(Value::as_str)
                                {
                                    if !arguments.is_empty() {
                                        acc.arguments = arguments.to_string();
                                    }
                                }
                            }
                            "reasoning" => {
                                let id = item
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .map(str::to_string)
                                    .unwrap_or_else(|| format!("reasoning_{index}"));
                                reasoning_items.insert(id, item.clone());
                            }
                            _ => {}
                        }
                    }
                    "response.function_call_arguments.delta" => {
                        let index = value
                            .get("output_index")
                            .and_then(Value::as_u64)
                            .unwrap_or(0) as usize;
                        if let Some(delta) = value.get("delta").and_then(Value::as_str) {
                            calls.entry(index).or_default().arguments.push_str(delta);
                        }
                    }
                    "response.completed" => {
                        if let Some(response) = value.get("response") {
                            if let Some(u) = response.get("usage").and_then(Value::as_object) {
                                usage.input = u
                                    .get("input_tokens")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(usage.input);
                                usage.output = u
                                    .get("output_tokens")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(usage.output);
                                usage.total = u
                                    .get("total_tokens")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(usage.input + usage.output);
                            }
                            if let Some(output) = response.get("output").and_then(Value::as_array) {
                                for (index, item) in output.iter().enumerate() {
                                    if item.get("type").and_then(Value::as_str) == Some("reasoning")
                                    {
                                        let id = item
                                            .get("id")
                                            .and_then(Value::as_str)
                                            .map(str::to_string)
                                            .unwrap_or_else(|| format!("reasoning_{index}"));
                                        reasoning_items.insert(id, item.clone());
                                    }
                                }
                            }
                            if response
                                .get("status")
                                .and_then(Value::as_str)
                                .map(|s| s == "incomplete")
                                .unwrap_or(false)
                            {
                                finish = FinishReason::Length;
                            }
                        }
                    }
                    "response.failed" => {
                        let msg = value
                            .get("response")
                            .and_then(|r| r.get("error"))
                            .and_then(|e| e.get("message"))
                            .and_then(Value::as_str)
                            .unwrap_or("responses API failure");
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
                        .call_id
                        .unwrap_or_else(|| format!("call_{}", ulid::Ulid::new())),
                    name,
                    arguments,
                })
            })
            .collect::<Vec<_>>();
        if !tool_calls.is_empty() {
            finish = FinishReason::ToolCalls;
        }
        if usage.total == 0 {
            usage.total = usage.input + usage.output;
        }
        Ok(ProviderResponse {
            text,
            thinking,
            thinking_signature: None,
            provider_items: reasoning_items.into_values().collect(),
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
