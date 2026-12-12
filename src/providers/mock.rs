use std::collections::HashMap;
use std::io::Write as _;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{Provider, ProviderRequest, ProviderResponse};
use crate::error::{ProviderError, ProviderErrorKind};
use crate::events::{AgentEvent, EventSink};
use crate::messages::{FinishReason, Role, ToolCall, Usage};

#[derive(Debug, Clone, Deserialize, Default)]
struct Scenario {
    #[serde(default)]
    steps: Vec<Step>,
    #[serde(default)]
    record_requests: Option<String>,
    #[serde(default)]
    chunk_delay_ms: Option<u64>,
    #[serde(default)]
    compaction_summary: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct Step {
    #[serde(default)]
    prompt_contains: Option<String>,
    #[serde(default)]
    expect: Option<Expect>,
    #[serde(default)]
    emit: Option<Emit>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct Expect {
    #[serde(default)]
    last_tool_result_contains: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct Emit {
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    thinking: Option<String>,
    #[serde(default)]
    tool_calls: Vec<MockToolCall>,
    #[serde(default)]
    stop_reason: Option<String>,
    #[serde(default)]
    usage: Option<MockUsage>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct MockToolCall {
    #[serde(default)]
    id: Option<String>,
    name: String,
    #[serde(default)]
    arguments: Value,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct MockUsage {
    #[serde(default)]
    input: u64,
    #[serde(default)]
    output: u64,
    #[serde(default)]
    total: u64,
}

struct State {
    scenario: Scenario,
}

pub struct MockProvider {
    state: Arc<Mutex<State>>,
}

fn shared_states() -> &'static Mutex<HashMap<String, Arc<Mutex<State>>>> {
    static STATES: OnceLock<Mutex<HashMap<String, Arc<Mutex<State>>>>> = OnceLock::new();
    STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

impl MockProvider {
    pub fn from_env() -> anyhow::Result<Self> {
        let scenario = match std::env::var("HARSNAKE_MOCK_SCENARIO") {
            Ok(path) if !path.is_empty() => {
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| anyhow::anyhow!("reading mock scenario {path}: {e}"))?;
                let parsed = serde_json::from_str(&text)
                    .map_err(|e| anyhow::anyhow!("parsing mock scenario {path}: {e}"))?;
                let mut states = shared_states().lock().unwrap();
                let state = states
                    .entry(path.clone())
                    .or_insert_with(|| Arc::new(Mutex::new(State { scenario: parsed })))
                    .clone();
                return Ok(Self { state });
            }
            _ => Scenario::default(),
        };
        Ok(Self {
            state: Arc::new(Mutex::new(State { scenario })),
        })
    }

    fn record(&self, request: &ProviderRequest) {
        let path = {
            let state = self.state.lock().ok();
            state
                .as_ref()
                .and_then(|s| s.scenario.record_requests.clone())
        };
        let Some(path) = path else { return };
        let messages = request
            .messages
            .iter()
            .map(|m| {
                json!({
                    "role": match m.role {
                        Role::System => "system",
                        Role::User => "user",
                        Role::Assistant => "assistant",
                        Role::Tool => "tool",
                    },
                    "text": m.text,
                    "thinking": m.thinking,
                    "tool_calls": m.tool_calls.iter().map(|c| json!({
                        "id": c.id, "name": c.name, "arguments": c.arguments
                    })).collect::<Vec<_>>(),
                    "tool_call_id": m.tool_call_id,
                    "tool_result": m.tool_result.as_ref().map(|r| json!({
                        "content": r.content, "is_error": r.is_error
                    })),
                })
            })
            .collect::<Vec<_>>();
        let line = json!({
            "model": request.model.id,
            "provider_model": request.model.model,
            "thinking": request.thinking,
            "purpose": match request.purpose {
                super::RequestPurpose::Chat => "chat",
                super::RequestPurpose::Compaction => "compaction",
            },
            "messages": messages,
            "tools": request.tools.iter().map(|t| t.name.clone()).collect::<Vec<_>>(),
        });
        if let Some(parent) = Path::new(&path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = writeln!(file, "{line}");
        }
    }

    async fn emit_text(
        &self,
        sink: &dyn EventSink,
        text: &str,
        thinking: &str,
        delay_ms: u64,
        cancel: &CancellationToken,
        message_id: &str,
    ) -> Result<(), ProviderError> {
        for piece in chunks(thinking) {
            tokio::select! {
                _ = cancel.cancelled() => return Err(ProviderError::new(ProviderErrorKind::Cancelled, "cancelled")),
                _ = tokio::time::sleep(std::time::Duration::from_millis(delay_ms)) => {}
            }
            sink.emit(AgentEvent::Thinking {
                text: piece,
                message_id: message_id.to_string(),
            });
        }
        for piece in chunks(text) {
            tokio::select! {
                _ = cancel.cancelled() => return Err(ProviderError::new(ProviderErrorKind::Cancelled, "cancelled")),
                _ = tokio::time::sleep(std::time::Duration::from_millis(delay_ms)) => {}
            }
            sink.emit(AgentEvent::Text {
                text: piece,
                message_id: message_id.to_string(),
            });
        }
        Ok(())
    }
}

fn chunks(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut current = String::new();
    for word in text.split_inclusive(' ') {
        if current.len() + word.len() > 24 && !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

#[async_trait]
impl Provider for MockProvider {
    async fn stream(
        &self,
        request: ProviderRequest,
        sink: &dyn EventSink,
        cancel: &CancellationToken,
    ) -> Result<ProviderResponse, ProviderError> {
        self.record(&request);
        let (step, delay, compaction_summary, message_id) = {
            let mut state = self
                .state
                .lock()
                .map_err(|_| ProviderError::new(ProviderErrorKind::Other, "mock state poisoned"))?;
            if request.purpose == super::RequestPurpose::Compaction {
                (
                    None,
                    state.scenario.chunk_delay_ms.unwrap_or(0),
                    state
                        .scenario
                        .compaction_summary
                        .clone()
                        .unwrap_or_else(default_summary),
                    format!("msg_{}", ulid::Ulid::new()),
                )
            } else {
                let prompt = request
                    .messages
                    .iter()
                    .rev()
                    .find(|message| message.role == Role::User)
                    .map(|message| message.text.as_str())
                    .unwrap_or("");
                let step = take_step(&mut state.scenario.steps, prompt);
                (
                    step,
                    state.scenario.chunk_delay_ms.unwrap_or(0),
                    String::new(),
                    format!("msg_{}", ulid::Ulid::new()),
                )
            }
        };

        if request.purpose == super::RequestPurpose::Compaction {
            return Ok(ProviderResponse {
                text: compaction_summary.clone(),
                thinking: String::new(),
                thinking_signature: None,
                provider_items: Vec::new(),
                tool_calls: Vec::new(),
                finish_reason: FinishReason::Stop,
                usage: Usage {
                    input: 100,
                    output: (compaction_summary.len() as u64 / 4).max(1),
                    total: 100 + (compaction_summary.len() as u64 / 4).max(1),
                },
            });
        }

        let step = step.unwrap_or_else(|| Step {
            prompt_contains: None,
            emit: Some(Emit {
                text: Some("OK".to_string()),
                ..Default::default()
            }),
            expect: None,
        });
        if let Some(expect) = &step.expect {
            if let Some(needle) = &expect.last_tool_result_contains {
                let last = request
                    .messages
                    .iter()
                    .rev()
                    .find_map(|m| m.tool_result.as_ref())
                    .map(|r| r.content.clone())
                    .unwrap_or_default();
                if !last.contains(needle) {
                    return Err(ProviderError::new(
                        ProviderErrorKind::Invalid,
                        format!(
                            "mock expectation not met: last tool result does not contain {needle:?}"
                        ),
                    ));
                }
            }
        }
        let emit = step.emit.unwrap_or_default();
        self.emit_text(
            sink,
            emit.text.as_deref().unwrap_or(""),
            emit.thinking.as_deref().unwrap_or(""),
            delay,
            cancel,
            &message_id,
        )
        .await?;
        let tool_calls = emit
            .tool_calls
            .into_iter()
            .map(|c| ToolCall {
                id: c
                    .id
                    .unwrap_or_else(|| format!("call_{}", ulid::Ulid::new())),
                name: c.name,
                arguments: c.arguments,
            })
            .collect::<Vec<_>>();
        let finish = match emit.stop_reason.as_deref() {
            Some("length") => FinishReason::Length,
            Some("tool_calls") => FinishReason::ToolCalls,
            Some("refusal") => FinishReason::Refusal,
            Some("error") => FinishReason::Error,
            _ if !tool_calls.is_empty() => FinishReason::ToolCalls,
            _ => FinishReason::Stop,
        };
        let usage = emit.usage.unwrap_or_default();
        Ok(ProviderResponse {
            text: emit.text.unwrap_or_default(),
            thinking: emit.thinking.unwrap_or_default(),
            thinking_signature: None,
            provider_items: Vec::new(),
            tool_calls,
            finish_reason: finish,
            usage: Usage {
                input: usage.input,
                output: usage.output,
                total: if usage.total == 0 {
                    usage.input + usage.output
                } else {
                    usage.total
                },
            },
        })
    }
}

fn default_summary() -> String {
    "## Goal\nContinue the task.\n\n## Progress\n- Compaction performed.\n\n## Next Steps\n1. Continue from the recent messages.".to_string()
}

fn take_step(steps: &mut Vec<Step>, prompt: &str) -> Option<Step> {
    if let Some(first) = steps.first() {
        if first.prompt_contains.is_none() {
            return Some(steps.remove(0));
        }
    }
    if let Some(index) = steps.iter().position(|step| {
        step.prompt_contains
            .as_ref()
            .map(|needle| prompt.contains(needle))
            .unwrap_or(false)
    }) {
        return Some(steps.remove(index));
    }
    let index = steps
        .iter()
        .position(|step| step.prompt_contains.is_none())?;
    Some(steps.remove(index))
}
