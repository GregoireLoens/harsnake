use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::config::{Config, ModelConfig, ProviderKind};
use crate::error::ProviderError;
use crate::events::EventSink;
use crate::messages::{FinishReason, Message, ToolCall, Usage};

pub mod anthropic;
pub mod mock;
pub mod openai;

#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestPurpose {
    Chat,
    Compaction,
}

#[derive(Debug, Clone)]
pub struct ProviderRequest {
    pub model: ModelConfig,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolSpec>,
    pub thinking: String,
    pub max_output_tokens: u64,
    pub purpose: RequestPurpose,
}

#[derive(Debug, Clone)]
pub struct ProviderResponse {
    pub text: String,
    pub thinking: String,
    pub tool_calls: Vec<ToolCall>,
    pub finish_reason: FinishReason,
    pub usage: Usage,
}

#[async_trait]
pub trait Provider: Send + Sync {
    async fn stream(
        &self,
        request: ProviderRequest,
        sink: &dyn EventSink,
        cancel: &CancellationToken,
    ) -> Result<ProviderResponse, ProviderError>;
}

pub fn build_provider(config: &Config, model: &ModelConfig) -> anyhow::Result<Arc<dyn Provider>> {
    let provider_cfg = config.provider(model)?;
    let api_key = config.api_key(provider_cfg);
    match provider_cfg.kind {
        ProviderKind::Openai => Ok(Arc::new(openai::OpenAiProvider::new(
            provider_cfg.base_url.clone(),
            api_key,
            provider_cfg.headers_env.clone(),
        ))),
        ProviderKind::Anthropic => Ok(Arc::new(anthropic::AnthropicProvider::new(
            provider_cfg.base_url.clone(),
            api_key,
            provider_cfg.headers_env.clone(),
        ))),
        ProviderKind::Mock => Ok(Arc::new(mock::MockProvider::from_env()?)),
    }
}

pub(crate) fn openai_endpoint(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if base.ends_with("/v1") {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    }
}

pub(crate) fn anthropic_endpoint(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if base.ends_with("/v1") {
        format!("{base}/messages")
    } else {
        format!("{base}/v1/messages")
    }
}

pub(crate) fn take_sse_event(buffer: &mut String) -> Option<String> {
    let (idx, sep) = buffer
        .find("\n\n")
        .map(|idx| (idx, 2))
        .or_else(|| buffer.find("\r\n\r\n").map(|idx| (idx, 4)))?;
    let event = buffer[..idx].to_string();
    buffer.drain(..idx + sep);
    let data = event
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .map(|line| line.trim_start())
        .collect::<Vec<_>>()
        .join("\n");
    (!data.is_empty()).then_some(data)
}

pub(crate) fn tool_kind(name: &str) -> &'static str {
    match name {
        "read_file" | "glob" | "grep" | "skill" => "read",
        "write_file" | "edit_file" => "edit",
        "bash" => "execute",
        _ if name.starts_with("mcp__") => "other",
        _ => "other",
    }
}

pub(crate) fn tool_title(name: &str, args: &Value) -> String {
    match name {
        "read_file" => format!(
            "Read {}",
            args.get("path").and_then(Value::as_str).unwrap_or("file")
        ),
        "write_file" => format!(
            "Write {}",
            args.get("path").and_then(Value::as_str).unwrap_or("file")
        ),
        "edit_file" => format!(
            "Edit {}",
            args.get("path").and_then(Value::as_str).unwrap_or("file")
        ),
        "bash" => format!(
            "Run {}",
            args.get("command")
                .and_then(Value::as_str)
                .unwrap_or("command")
        ),
        "glob" => format!(
            "Find {}",
            args.get("pattern").and_then(Value::as_str).unwrap_or("*")
        ),
        "grep" => format!(
            "Search {}",
            args.get("pattern").and_then(Value::as_str).unwrap_or("")
        ),
        "skill" => format!(
            "Load skill {}",
            args.get("name").and_then(Value::as_str).unwrap_or("")
        ),
        other => other.to_string(),
    }
}
