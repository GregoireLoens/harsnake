use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::auth::{self, ResolvedAuth};
use crate::config::{ApiKind, AuthMode, Config, ModelConfig};
use crate::error::ProviderError;
use crate::events::EventSink;
use crate::messages::{FinishReason, Message, ToolCall, Usage};

pub mod anthropic;
pub mod google;
pub mod mock;
pub mod openai;
pub mod openai_responses;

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
    pub thinking_signature: Option<String>,
    pub provider_items: Vec<Value>,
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

pub async fn build_provider(
    config: &Config,
    model: &ModelConfig,
) -> anyhow::Result<Arc<dyn Provider>> {
    let provider_cfg = config.provider(model)?;
    let auth = auth::resolve(provider_cfg, &model.provider).await?;
    let base_url = model
        .base_url
        .clone()
        .unwrap_or_else(|| provider_cfg.base_url.clone());
    let api = model.api.unwrap_or_else(|| provider_cfg.effective_api());
    let mut model = model.clone();
    model.api = Some(api);
    if model.thinking.format == crate::config::ThinkingFormat::Auto {
        if let Some(format) = provider_cfg.compat.thinking_format {
            model.thinking.format = format;
        }
    }
    build_provider_with_auth(api, base_url, auth, model)
}

fn build_provider_with_auth(
    api: ApiKind,
    base_url: String,
    auth: ResolvedAuth,
    model: ModelConfig,
) -> anyhow::Result<Arc<dyn Provider>> {
    match api {
        ApiKind::OpenaiCompletions => {
            Ok(Arc::new(openai::OpenAiProvider::new(base_url, auth, model)))
        }
        ApiKind::OpenaiResponses => Ok(Arc::new(openai_responses::OpenAiResponsesProvider::new(
            base_url, auth, model,
        ))),
        ApiKind::AnthropicMessages => Ok(Arc::new(anthropic::AnthropicProvider::new(
            base_url, auth, model,
        ))),
        ApiKind::GoogleGenerativeAi => {
            Ok(Arc::new(google::GoogleProvider::new(base_url, auth, model)))
        }
        ApiKind::Mock => Ok(Arc::new(mock::MockProvider::from_env()?)),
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

pub(crate) fn openai_responses_endpoint(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if base.ends_with("/v1") {
        format!("{base}/responses")
    } else {
        format!("{base}/v1/responses")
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

pub(crate) fn google_endpoint(base_url: &str, model: &str, api_key: Option<&str>) -> String {
    let base = base_url.trim_end_matches('/');
    let base = if base.ends_with("/v1beta") || base.ends_with("/v1") {
        base.to_string()
    } else {
        format!("{base}/v1beta")
    };
    let mut url = format!(
        "{base}/models/{}:streamGenerateContent?alt=sse",
        model.trim_start_matches("models/")
    );
    if let Some(key) = api_key {
        url.push_str("&key=");
        url.push_str(&urlencoding(key));
    }
    url
}

fn urlencoding(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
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
        "spawn_agent" => format!(
            "Subagent: {}",
            args.get("description")
                .and_then(Value::as_str)
                .or_else(|| args.get("agent").and_then(Value::as_str))
                .unwrap_or("agent")
        ),
        "agent_status" => "Subagent status".into(),
        "agent_wait" => "Wait for subagent".into(),
        "agent_cancel" => "Cancel subagent".into(),
        "agent_send" => "Send to subagent".into(),
        "agent_apply" => "Apply subagent changes".into(),
        "agent_list" => "List subagents".into(),
        other => other.to_string(),
    }
}

pub(crate) fn apply_auth_headers(
    mut builder: reqwest::RequestBuilder,
    auth: &ResolvedAuth,
    api_key_header: &str,
) -> reqwest::RequestBuilder {
    for (name, value) in &auth.headers {
        if name.eq_ignore_ascii_case("authorization") {
            builder = builder.header("authorization", value);
        } else {
            builder = builder.header(name, value);
        }
    }
    let has_authorization = auth
        .headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("authorization"));
    if auth.mode == AuthMode::OAuth {
        if let Some(token) = &auth.api_key {
            if !has_authorization {
                builder = builder.header("authorization", format!("Bearer {token}"));
            }
        }
        return builder;
    }
    if let Some(key) = &auth.api_key {
        if !auth
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case(api_key_header))
            && !has_authorization
        {
            builder = builder.header(api_key_header, key);
        }
    } else if let Some(key) = &auth.bearer {
        if !has_authorization {
            builder = builder.header("authorization", format!("Bearer {key}"));
        }
    }
    builder
}
