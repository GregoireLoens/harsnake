use std::collections::BTreeMap;

use async_trait::async_trait;
use futures_util::StreamExt;
use reqwest::Client;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{
    Provider, ProviderRequest, ProviderResponse, ToolSpec, apply_auth_headers, openai_endpoint,
    take_sse_event,
};
use crate::auth::ResolvedAuth;
use crate::config::{ModelConfig, ThinkingFormat};
use crate::error::{ProviderError, ProviderErrorKind};
use crate::events::{AgentEvent, EventSink};
use crate::messages::{FinishReason, Message, Role, ToolCall, Usage};

pub struct OpenAiProvider {
    base_url: String,
    auth: ResolvedAuth,
    model: ModelConfig,
    session_id: String,
    client: Client,
}

impl OpenAiProvider {
    pub fn new(base_url: String, auth: ResolvedAuth, model: ModelConfig) -> Self {
        Self {
            base_url,
            auth,
            model,
            session_id: format!("ses_{}", ulid::Ulid::new()),
            client: Client::new(),
        }
    }

    fn request_body(&self, req: &ProviderRequest) -> Value {
        let mut body = json!({
            "model": req.model.model,
            "messages": req.messages.iter().map(message_to_openai).collect::<Vec<_>>(),
            "stream": true,
            "stream_options": {"include_usage": true},
            "max_tokens": req.max_output_tokens,
        });
        if req.purpose == super::RequestPurpose::Chat && !req.tools.is_empty() {
            body["tools"] = Value::Array(req.tools.iter().map(tool_to_openai).collect());
            body["tool_choice"] = json!("auto");
        }
        if req.thinking != "off" {
            match req.model.effective_format() {
                ThinkingFormat::EnableThinking => {
                    body["enable_thinking"] = json!(true);
                }
                ThinkingFormat::ChatTemplateKwargs => {
                    body["chat_template_kwargs"] = json!({"enable_thinking": true});
                }
                ThinkingFormat::ThinkingBudget => {
                    if let Some(budget) = req.model.thinking_budget(&req.thinking) {
                        body["thinking_budget"] = json!(budget);
                    }
                }
                ThinkingFormat::ThinkingType => {
                    body["thinking"] = json!({"type": "enabled"});
                }
                ThinkingFormat::None => {}
                ThinkingFormat::OpenaiReasoningObject => {
                    if let Some(value) = req.model.provider_value(&req.thinking) {
                        body["reasoning"] = json!({"effort": value});
                    }
                }
                _ => {
                    if let Some(value) = req.model.provider_value(&req.thinking) {
                        body["reasoning_effort"] = json!(value);
                    }
                }
            }
        }
        if self.base_url.contains("api.openai.com") {
            body["max_completion_tokens"] = body["max_tokens"].clone();
            if let Some(obj) = body.as_object_mut() {
                obj.remove("max_tokens");
            }
        }
        body
    }
}

fn tool_to_openai(tool: &ToolSpec) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": tool.name,
            "description": tool.description,
            "parameters": tool.input_schema,
        }
    })
}

fn message_to_openai(message: &Message) -> Value {
    match message.role {
        Role::System => json!({"role": "system", "content": message.text}),
        Role::User => json!({"role": "user", "content": message.text}),
        Role::Assistant => {
            let mut obj = json!({"role": "assistant"});
            if message.text.is_empty() {
                obj["content"] = Value::Null;
            } else {
                obj["content"] = json!(message.text);
            }
            if !message.tool_calls.is_empty() {
                obj["tool_calls"] = Value::Array(
                    message
                        .tool_calls
                        .iter()
                        .map(|call| {
                            json!({
                                "id": call.id,
                                "type": "function",
                                "function": {
                                    "name": call.name,
                                    "arguments": call.arguments.to_string(),
                                }
                            })
                        })
                        .collect(),
                );
            }
            obj
        }
        Role::Tool => json!({
            "role": "tool",
            "tool_call_id": message.tool_call_id.clone().unwrap_or_default(),
            "content": message.text,
        }),
    }
}

#[derive(Default)]
struct Acc {
    id: Option<String>,
    name: Option<String>,
    arguments: String,
}

#[async_trait]
impl Provider for OpenAiProvider {
    async fn stream(
        &self,
        request: ProviderRequest,
        sink: &dyn EventSink,
        cancel: &CancellationToken,
    ) -> Result<ProviderResponse, ProviderError> {
        let url = openai_endpoint(&self.base_url);
        let body = self.request_body(&request);
        let mut builder = self
            .client
            .post(&url)
            .header("content-type", "application/json")
            .header("accept", "text/event-stream")
            .json(&body);
        builder = apply_auth_headers(builder, &self.auth, "authorization");
        if self.base_url.contains("opencode.ai") {
            builder = builder.header("x-opencode-session", &self.session_id);
        }
        if !self.model.headers.is_empty() {
            for (name, value) in &self.model.headers {
                builder = builder.header(name, value);
            }
        }
        let response = builder.send().await.map_err(map_reqwest_error)?;
        let status = response.status();
        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            return Err(map_http_error(status.as_u16(), &text));
        }

        let message_id = format!("msg_{}", ulid::Ulid::new());
        let mut buffer = String::new();
        let mut text = String::new();
        let mut thinking = String::new();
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
                    return Err(map_http_error(400, msg));
                }
                if let Some(u) = value.get("usage").and_then(|u| u.as_object()) {
                    usage.input = u
                        .get("prompt_tokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(usage.input);
                    usage.output = u
                        .get("completion_tokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(usage.output);
                    usage.total = u
                        .get("total_tokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(usage.input + usage.output);
                }
                let Some(choice) = value
                    .get("choices")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                else {
                    continue;
                };
                if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
                    finish = match reason {
                        "length" => FinishReason::Length,
                        "tool_calls" => FinishReason::ToolCalls,
                        "content_filter" => FinishReason::ContentFilter,
                        _ => FinishReason::Stop,
                    };
                }
                if let Some(delta) = choice.get("delta") {
                    if let Some(content) = delta.get("content").and_then(Value::as_str) {
                        if !content.is_empty() {
                            text.push_str(content);
                            sink.emit(AgentEvent::Text {
                                text: content.to_string(),
                                message_id: message_id.clone(),
                            });
                        }
                    }
                    for key in ["reasoning_content", "reasoning"] {
                        if let Some(content) = delta.get(key).and_then(Value::as_str) {
                            if !content.is_empty() {
                                thinking.push_str(content);
                                sink.emit(AgentEvent::Thinking {
                                    text: content.to_string(),
                                    message_id: message_id.clone(),
                                });
                            }
                        }
                    }
                    if let Some(tool_calls) = delta.get("tool_calls").and_then(Value::as_array) {
                        for call in tool_calls {
                            let index =
                                call.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                            let acc = calls.entry(index).or_default();
                            if let Some(id) = call.get("id").and_then(Value::as_str) {
                                if !id.is_empty() {
                                    acc.id = Some(id.to_string());
                                }
                            }
                            if let Some(function) = call.get("function") {
                                if let Some(name) = function.get("name").and_then(Value::as_str) {
                                    if !name.is_empty() {
                                        acc.name = Some(name.to_string());
                                    }
                                }
                                if let Some(args) =
                                    function.get("arguments").and_then(Value::as_str)
                                {
                                    acc.arguments.push_str(args);
                                }
                            }
                        }
                    }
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
        Ok(ProviderResponse {
            text,
            thinking,
            thinking_signature: None,
            provider_items: Vec::new(),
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

pub(crate) fn map_http_error(status: u16, body: &str) -> ProviderError {
    let lower = body.to_lowercase();
    let kind = match status {
        401 | 403 => ProviderErrorKind::Auth,
        429 => ProviderErrorKind::RateLimit,
        408 | 500..=599 => ProviderErrorKind::Transient,
        400..=499
            if lower.contains("context")
                && (lower.contains("length")
                    || lower.contains("window")
                    || lower.contains("maximum")) =>
        {
            ProviderErrorKind::ContextOverflow
        }
        400..=499 => ProviderErrorKind::Invalid,
        _ => ProviderErrorKind::Other,
    };
    ProviderError::new(kind, format!("HTTP {status}: {}", truncate(body, 2000)))
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        let mut end = max;
        while end > 0 && !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}...", &s[..end])
    }
}
