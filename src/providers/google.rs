use std::collections::HashMap;

use async_trait::async_trait;
use futures_util::StreamExt;
use reqwest::Client;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{
    Provider, ProviderRequest, ProviderResponse, ToolSpec, apply_auth_headers, google_endpoint,
    take_sse_event,
};
use crate::auth::ResolvedAuth;
use crate::config::{ModelConfig, ThinkingFormat};
use crate::error::{ProviderError, ProviderErrorKind};
use crate::events::{AgentEvent, EventSink};
use crate::messages::{FinishReason, Message, Role, ToolCall, Usage};

pub struct GoogleProvider {
    base_url: String,
    auth: ResolvedAuth,
    model: ModelConfig,
    client: Client,
}

impl GoogleProvider {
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
        let contents = google_contents(&req.messages);
        let mut body = json!({
            "contents": contents,
            "generationConfig": {
                "maxOutputTokens": req.max_output_tokens,
            }
        });
        if !system.is_empty() {
            body["systemInstruction"] = json!({"parts": [{"text": system}]});
        }
        if req.purpose == super::RequestPurpose::Chat && !req.tools.is_empty() {
            body["tools"] = json!([{
                "functionDeclarations": req.tools.iter().map(tool_to_google).collect::<Vec<_>>()
            }]);
        }
        if req.thinking != "off" {
            let format = req.model.effective_format();
            let thinking = match format {
                ThinkingFormat::GoogleBudget => req
                    .model
                    .thinking_budget(&req.thinking)
                    .map(|budget| json!({"thinkingBudget": budget, "includeThoughts": true})),
                _ => req
                    .model
                    .provider_value(&req.thinking)
                    .map(|level| json!({"thinkingLevel": level, "includeThoughts": true})),
            };
            if let Some(thinking) = thinking {
                body["generationConfig"]["thinkingConfig"] = thinking;
            }
        }
        body
    }
}

fn tool_to_google(tool: &ToolSpec) -> Value {
    json!({
        "name": tool.name,
        "description": tool.description,
        "parameters": tool.input_schema,
    })
}

fn google_contents(messages: &[Message]) -> Vec<Value> {
    let mut tool_names: HashMap<String, String> = HashMap::new();
    let mut out: Vec<Value> = Vec::new();
    let mut pending_parts: Vec<Value> = Vec::new();
    for message in messages {
        match message.role {
            Role::System => {}
            Role::User => {
                flush_parts(&mut out, &mut pending_parts);
                push_content(&mut out, "user", vec![json!({"text": message.text})]);
            }
            Role::Assistant => {
                flush_parts(&mut out, &mut pending_parts);
                let mut parts = Vec::new();
                if !message.thinking.is_empty() {
                    parts.push(json!({"text": message.thinking, "thought": true}));
                }
                if !message.text.is_empty() {
                    parts.push(json!({"text": message.text}));
                }
                for call in &message.tool_calls {
                    tool_names.insert(call.id.clone(), call.name.clone());
                    parts.push(json!({
                        "functionCall": {"name": call.name, "args": call.arguments}
                    }));
                }
                if !parts.is_empty() {
                    push_content(&mut out, "model", parts);
                }
            }
            Role::Tool => {
                let name = message
                    .tool_call_id
                    .as_ref()
                    .and_then(|id| tool_names.get(id))
                    .cloned()
                    .unwrap_or_else(|| "tool".to_string());
                let text = message
                    .tool_result
                    .as_ref()
                    .map(|r| r.content.clone())
                    .unwrap_or_else(|| message.text.clone());
                pending_parts.push(json!({
                    "functionResponse": {
                        "name": name,
                        "response": google_response(&text),
                    }
                }));
            }
        }
    }
    flush_parts(&mut out, &mut pending_parts);
    out
}

fn flush_parts(out: &mut Vec<Value>, pending: &mut Vec<Value>) {
    if !pending.is_empty() {
        let parts = std::mem::take(pending);
        if let Some(last) = out.last_mut() {
            if last.get("role").and_then(Value::as_str) == Some("user") {
                if let Some(array) = last.get_mut("parts").and_then(Value::as_array_mut) {
                    array.extend(parts);
                    return;
                }
            }
        }
        out.push(json!({"role": "user", "parts": parts}));
    }
}

fn push_content(out: &mut Vec<Value>, role: &str, parts: Vec<Value>) {
    if let Some(last) = out.last_mut() {
        if last.get("role").and_then(Value::as_str) == Some(role) {
            if let Some(array) = last.get_mut("parts").and_then(Value::as_array_mut) {
                array.extend(parts);
                return;
            }
        }
    }
    out.push(json!({"role": role, "parts": parts}));
}

fn google_response(text: &str) -> Value {
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        if value.is_object() {
            return value;
        }
    }
    json!({"result": text})
}

#[async_trait]
impl Provider for GoogleProvider {
    async fn stream(
        &self,
        request: ProviderRequest,
        sink: &dyn EventSink,
        cancel: &CancellationToken,
    ) -> Result<ProviderResponse, ProviderError> {
        let url = google_endpoint(&self.base_url, &request.model.model, None);
        let body = self.request_body(&request);
        let mut builder = self
            .client
            .post(&url)
            .header("content-type", "application/json")
            .header("accept", "text/event-stream")
            .json(&body);
        builder = apply_auth_headers(builder, &self.auth, "x-goog-api-key");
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
        let mut tool_calls = Vec::new();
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
                        .unwrap_or("google error");
                    return Err(super::openai::map_http_error(400, msg));
                }
                if let Some(u) = value.get("usageMetadata").and_then(Value::as_object) {
                    usage.input = u
                        .get("promptTokenCount")
                        .and_then(Value::as_u64)
                        .unwrap_or(usage.input);
                    usage.output = u
                        .get("candidatesTokenCount")
                        .and_then(Value::as_u64)
                        .unwrap_or(usage.output);
                    usage.total = u
                        .get("totalTokenCount")
                        .and_then(Value::as_u64)
                        .unwrap_or(usage.input + usage.output);
                }
                let Some(candidate) = value
                    .get("candidates")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                else {
                    continue;
                };
                if let Some(reason) = candidate.get("finishReason").and_then(Value::as_str) {
                    finish = match reason {
                        "MAX_TOKENS" => FinishReason::Length,
                        "SAFETY" | "RECITATION" | "BLOCKLIST" | "PROHIBITED_CONTENT" => {
                            FinishReason::ContentFilter
                        }
                        _ => FinishReason::Stop,
                    };
                }
                if let Some(parts) = candidate
                    .get("content")
                    .and_then(|c| c.get("parts"))
                    .and_then(Value::as_array)
                {
                    for part in parts {
                        if let Some(call) = part.get("functionCall") {
                            let name = call
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("tool")
                                .to_string();
                            let arguments = call.get("args").cloned().unwrap_or(Value::Null);
                            tool_calls.push(ToolCall {
                                id: format!("call_{}", ulid::Ulid::new()),
                                name,
                                arguments,
                            });
                        } else if let Some(piece) = part.get("text").and_then(Value::as_str) {
                            if part
                                .get("thought")
                                .and_then(Value::as_bool)
                                .unwrap_or(false)
                            {
                                thinking.push_str(piece);
                                sink.emit(AgentEvent::Thinking {
                                    text: piece.to_string(),
                                    message_id: message_id.clone(),
                                });
                            } else {
                                text.push_str(piece);
                                sink.emit(AgentEvent::Text {
                                    text: piece.to_string(),
                                    message_id: message_id.clone(),
                                });
                            }
                        }
                    }
                }
            }
        }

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
