use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::config::{Config, ModelConfig};
use crate::error::ProviderErrorKind;
use crate::events::{AgentEvent, EventDiff, EventSink, ToolStatus};
use crate::messages::{FinishReason, Message, Role, StopReason, ToolResult};
use crate::providers::{
    Provider, ProviderRequest, ProviderResponse, RequestPurpose, build_provider, tool_kind,
    tool_title,
};
use crate::skills::SkillRegistry;
use crate::tools::{ToolOutcome, ToolRegistry};

pub struct SessionState {
    pub model: String,
    pub thinking: String,
    pub messages: Vec<Message>,
    pub summary: Option<String>,
    pub loaded_skills: HashSet<String>,
    pub compactions: usize,
}

pub struct SessionRuntime {
    pub id: String,
    pub cwd: PathBuf,
    pub state: Mutex<SessionState>,
}

impl SessionRuntime {
    pub fn new(id: String, cwd: PathBuf, model: String, thinking: String) -> Self {
        Self {
            id,
            cwd,
            state: Mutex::new(SessionState {
                model,
                thinking,
                messages: Vec::new(),
                summary: None,
                loaded_skills: HashSet::new(),
                compactions: 0,
            }),
        }
    }
}

pub struct Agent {
    config: Arc<Config>,
    skills: Arc<SkillRegistry>,
    tools: Arc<ToolRegistry>,
    instructions: bool,
    max_turn_requests: usize,
    providers: Mutex<HashMap<String, Arc<dyn Provider>>>,
}

impl Agent {
    pub fn new(
        config: Arc<Config>,
        skills: Arc<SkillRegistry>,
        tools: Arc<ToolRegistry>,
        instructions: bool,
    ) -> Self {
        Self {
            max_turn_requests: config.max_turn_requests,
            config,
            skills,
            tools,
            instructions,
            providers: Mutex::new(HashMap::new()),
        }
    }

    pub fn skills(&self) -> &SkillRegistry {
        &self.skills
    }

    async fn provider(&self, model: &ModelConfig) -> Result<Arc<dyn Provider>> {
        if let Some(p) = self.providers.lock().await.get(&model.id) {
            return Ok(p.clone());
        }
        let provider = build_provider(&self.config, model)?;
        self.providers
            .lock()
            .await
            .insert(model.id.clone(), provider.clone());
        Ok(provider)
    }

    pub async fn run_turn(
        &self,
        session: Arc<SessionRuntime>,
        user_text: String,
        forced_skills: Vec<String>,
        sink: &dyn EventSink,
        cancel: CancellationToken,
    ) -> Result<StopReason> {
        let (user_text, command_skill) = parse_skill_command(&user_text);
        let mut extra_system = String::new();
        let mut forced = forced_skills;
        if let Some((name, rest)) = command_skill {
            forced.push(name);
            if rest.trim().is_empty() {
                // handled below
            }
        }
        let user_text = if user_text.trim().is_empty() {
            "Apply this skill.".to_string()
        } else {
            user_text
        };
        for name in &forced {
            match self.skills.load_explicit(name) {
                Ok((text, dir)) => {
                    extra_system.push_str(&format!(
                        "\n\n## Loaded skill: {name}\nPath: {}\n\n{text}\n",
                        dir.display()
                    ));
                }
                Err(e) => {
                    sink.emit(AgentEvent::Error {
                        code: "skill".into(),
                        message: e.clone(),
                        retryable: false,
                    });
                    bail!(e);
                }
            }
        }

        {
            let mut state = session.state.lock().await;
            state.messages.push(Message::user(user_text));
            state.compactions = 0;
            state.loaded_skills.clear();
        }

        let (model_id, thinking) = {
            let state = session.state.lock().await;
            (state.model.clone(), state.thinking.clone())
        };
        sink.emit(AgentEvent::TurnStarted {
            model: model_id,
            thinking,
        });

        let mut request_count = 0usize;
        let mut continuation_count = 0usize;
        let mut empty_retry = false;
        loop {
            if cancel.is_cancelled() {
                sink.emit(AgentEvent::TurnFinished {
                    stop_reason: StopReason::Cancelled.as_str().into(),
                });
                return Ok(StopReason::Cancelled);
            }
            if self.max_turn_requests > 0 && request_count >= self.max_turn_requests {
                sink.emit(AgentEvent::TurnFinished {
                    stop_reason: StopReason::MaxTurnRequests.as_str().into(),
                });
                return Ok(StopReason::MaxTurnRequests);
            }

            match self.maybe_compact(&session, sink, &cancel, false).await {
                Ok(true) => request_count += 1,
                Ok(false) => {}
                Err(e) => {
                    sink.emit(AgentEvent::Error {
                        code: "context".into(),
                        message: e.to_string(),
                        retryable: false,
                    });
                    return Err(e);
                }
            }

            let (model, thinking, messages, summary) = {
                let state = session.state.lock().await;
                let model = self
                    .config
                    .model(&state.model)
                    .cloned()
                    .with_context(|| format!("unknown model '{}'", state.model))?;
                (
                    model,
                    state.thinking.clone(),
                    state.messages.clone(),
                    state.summary.clone(),
                )
            };
            if !model.supports_thinking(&thinking) {
                bail!(
                    "thinking level '{}' is not supported by model '{}'",
                    thinking,
                    model.id
                );
            }

            let mut system = self.system_prompt(&session.cwd, &model, &thinking).await;
            system.push_str(&extra_system);
            if let Some(summary) = &summary {
                system.push_str("\n\n## Compacted context summary\n");
                system.push_str(summary);
            }
            let mut provider_messages = vec![Message::system(system)];
            provider_messages.extend(messages);

            let tools = self.tool_specs();
            let request = ProviderRequest {
                model: model.clone(),
                messages: provider_messages,
                tools,
                thinking: thinking.clone(),
                max_output_tokens: model.max_output_tokens,
                purpose: RequestPurpose::Chat,
            };
            let provider = self.provider(&model).await?;
            let response = match self
                .provider_with_retry(provider.clone(), request, sink, &cancel)
                .await
            {
                Ok(r) => r,
                Err(e) if e.kind == ProviderErrorKind::ContextOverflow => {
                    if let Err(ce) = self.maybe_compact(&session, sink, &cancel, true).await {
                        sink.emit(AgentEvent::Error {
                            code: "context".into(),
                            message: ce.to_string(),
                            retryable: false,
                        });
                        return Err(ce);
                    }
                    let (messages, summary) = {
                        let state = session.state.lock().await;
                        (state.messages.clone(), state.summary.clone())
                    };
                    let mut system = self.system_prompt(&session.cwd, &model, &thinking).await;
                    system.push_str(&extra_system);
                    if let Some(summary) = &summary {
                        system.push_str("\n\n## Compacted context summary\n");
                        system.push_str(summary);
                    }
                    let mut provider_messages = vec![Message::system(system)];
                    provider_messages.extend(messages);
                    let request = ProviderRequest {
                        model: model.clone(),
                        messages: provider_messages,
                        tools: self.tool_specs(),
                        thinking: thinking.clone(),
                        max_output_tokens: model.max_output_tokens,
                        purpose: RequestPurpose::Chat,
                    };
                    self.provider_with_retry(provider, request, sink, &cancel)
                        .await?
                }
                Err(e) => {
                    sink.emit(AgentEvent::Error {
                        code: format!("{:?}", e.kind).to_lowercase(),
                        message: e.message.clone(),
                        retryable: e.retryable(),
                    });
                    return Err(e.into());
                }
            };
            request_count += 1;
            if response.usage.total > 0 {
                sink.emit(AgentEvent::Usage {
                    used: response.usage.total,
                    size: model.context_window,
                });
            }

            {
                let mut state = session.state.lock().await;
                state.messages.push(Message::assistant(
                    response.text.clone(),
                    response.thinking.clone(),
                    response.tool_calls.clone(),
                ));
            }

            if response.tool_calls.is_empty() {
                match response.finish_reason {
                    FinishReason::Length => {
                        continuation_count += 1;
                        if continuation_count <= 2 {
                            let mut state = session.state.lock().await;
                            state.messages.push(Message::user(
                                "Continue exactly where you left off. Do not repeat yourself.",
                            ));
                            continue;
                        }
                        sink.emit(AgentEvent::TurnFinished {
                            stop_reason: StopReason::MaxTokens.as_str().into(),
                        });
                        return Ok(StopReason::MaxTokens);
                    }
                    FinishReason::Refusal => {
                        sink.emit(AgentEvent::TurnFinished {
                            stop_reason: StopReason::Refusal.as_str().into(),
                        });
                        return Ok(StopReason::Refusal);
                    }
                    FinishReason::Error => {
                        bail!("provider returned an error finish reason");
                    }
                    _ => {}
                }
                if response.text.trim().is_empty() && !empty_retry {
                    empty_retry = true;
                    let mut state = session.state.lock().await;
                    state.messages.push(Message::user(
                        "Continue the task. Do not return an empty response.",
                    ));
                    continue;
                }
                if response.text.trim().is_empty() {
                    bail!("provider returned an empty response twice");
                }
                sink.emit(AgentEvent::TurnFinished {
                    stop_reason: StopReason::EndTurn.as_str().into(),
                });
                return Ok(StopReason::EndTurn);
            }

            for call in &response.tool_calls {
                let locations = self.tool_locations(&call.name, &call.arguments);
                sink.emit(AgentEvent::ToolCall {
                    id: call.id.clone(),
                    name: call.name.clone(),
                    title: tool_title(&call.name, &call.arguments),
                    kind: tool_kind(&call.name).to_string(),
                    input: call.arguments.clone(),
                    locations: locations.clone(),
                });
                sink.emit(AgentEvent::ToolUpdate {
                    id: call.id.clone(),
                    status: ToolStatus::InProgress,
                    content: None,
                    locations: locations.clone(),
                    diff: None,
                });
                let outcome = self.execute_tool(&session, call, &cancel).await;
                sink.emit(AgentEvent::ToolUpdate {
                    id: call.id.clone(),
                    status: if outcome.is_error {
                        ToolStatus::Failed
                    } else {
                        ToolStatus::Completed
                    },
                    content: Some(outcome.content.clone()),
                    locations: outcome.locations.clone(),
                    diff: outcome.diff.as_ref().map(|d| EventDiff {
                        path: d.path.clone(),
                        old_text: d.old_text.clone(),
                        new_text: d.new_text.clone(),
                    }),
                });
                {
                    let mut state = session.state.lock().await;
                    state.messages.push(Message::tool(ToolResult {
                        tool_call_id: call.id.clone(),
                        content: outcome.content,
                        is_error: outcome.is_error,
                    }));
                }
            }
        }
    }

    fn tool_specs(&self) -> Vec<crate::providers::ToolSpec> {
        let mut specs = self.tools.specs();
        if let Some(skill) = self.skills.tool_spec() {
            specs.push(skill);
        }
        specs
    }

    async fn execute_tool(
        &self,
        session: &Arc<SessionRuntime>,
        call: &crate::messages::ToolCall,
        cancel: &CancellationToken,
    ) -> ToolOutcome {
        if call.name == "skill" {
            let name = call
                .arguments
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let already = {
                let state = session.state.lock().await;
                state.loaded_skills.contains(name)
            };
            let Some(skill) = self.skills.find(name) else {
                return ToolOutcome {
                    content: format!("unknown skill '{name}'"),
                    is_error: true,
                    locations: Vec::new(),
                    diff: None,
                };
            };
            if already {
                return ToolOutcome {
                    content: format!(
                        "Skill '{name}' is already loaded in this turn. Path: {}",
                        skill.dir.display()
                    ),
                    is_error: false,
                    locations: vec![crate::events::ToolLocation {
                        path: skill.path.display().to_string(),
                        line: None,
                    }],
                    diff: None,
                };
            }
            match self.skills.load(name) {
                Ok((text, dir)) => {
                    let mut state = session.state.lock().await;
                    state.loaded_skills.insert(name.to_string());
                    ToolOutcome {
                        content: format!("Skill: {name}\nPath: {}\n\n{text}", dir.display()),
                        is_error: false,
                        locations: vec![crate::events::ToolLocation {
                            path: skill.path.display().to_string(),
                            line: None,
                        }],
                        diff: None,
                    }
                }
                Err(e) => ToolOutcome {
                    content: e,
                    is_error: true,
                    locations: Vec::new(),
                    diff: None,
                },
            }
        } else {
            self.tools.execute(call, cancel).await
        }
    }

    fn tool_locations(
        &self,
        name: &str,
        args: &serde_json::Value,
    ) -> Vec<crate::events::ToolLocation> {
        if let Some(path) = args.get("path").and_then(serde_json::Value::as_str) {
            if matches!(
                name,
                "read_file" | "write_file" | "edit_file" | "glob" | "grep"
            ) {
                return vec![crate::events::ToolLocation {
                    path: session_path(&self.tools, path),
                    line: None,
                }];
            }
        }
        Vec::new()
    }

    async fn system_prompt(&self, cwd: &Path, model: &ModelConfig, thinking: &str) -> String {
        let mut prompt = String::from(
            "You are Harsnake, an autonomous coding agent.\n\
             Work until the task is fully complete. Do not stop to ask for permission or confirmation.\n\
             Use the available tools to inspect, edit, and verify code. Prefer reading before editing.\n\
             Run the relevant tests or commands when appropriate. If a tool fails, diagnose and retry.\n\
             Keep the user informed with short progress messages, but do not ask them to proceed.\n\
             All tool calls are auto-approved.\n",
        );
        prompt.push_str(&format!(
            "\nEnvironment:\n- cwd: {}\n- os: {}\n- model: {}\n- thinking: {}\n",
            cwd.display(),
            std::env::consts::OS,
            model.display_name(),
            thinking
        ));
        if self.instructions {
            let agents = cwd.join("AGENTS.md");
            if let Ok(text) = std::fs::read_to_string(&agents) {
                if !text.trim().is_empty() {
                    let text = truncate_chars(&text, 32 * 1024);
                    prompt.push_str("\n## Project instructions (AGENTS.md)\n");
                    prompt.push_str(&text);
                    prompt.push('\n');
                }
            }
        }
        prompt.push_str(&self.skills.metadata_prompt());
        prompt
    }

    async fn provider_with_retry(
        &self,
        provider: Arc<dyn Provider>,
        request: ProviderRequest,
        sink: &dyn EventSink,
        cancel: &CancellationToken,
    ) -> std::result::Result<ProviderResponse, crate::error::ProviderError> {
        let mut attempt = 0usize;
        loop {
            match provider.stream(request.clone(), sink, cancel).await {
                Ok(response) => return Ok(response),
                Err(e) if e.kind == ProviderErrorKind::Cancelled => return Err(e),
                Err(e) if e.retryable() && attempt < 3 => {
                    attempt += 1;
                    let delay = e
                        .retry_after
                        .unwrap_or_else(|| Duration::from_secs(2u64.pow(attempt as u32)))
                        .min(Duration::from_secs(60));
                    tokio::select! {
                        _ = cancel.cancelled() => return Err(crate::error::ProviderError::new(
                            ProviderErrorKind::Cancelled, "cancelled"
                        )),
                        _ = tokio::time::sleep(delay) => {}
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }

    async fn maybe_compact(
        &self,
        session: &Arc<SessionRuntime>,
        sink: &dyn EventSink,
        cancel: &CancellationToken,
        force: bool,
    ) -> Result<bool> {
        let config = &self.config.compaction;
        if !config.enabled {
            return Ok(false);
        }
        let (model, messages, summary, compactions) = {
            let state = session.state.lock().await;
            let model = self
                .config
                .model(&state.model)
                .cloned()
                .with_context(|| format!("unknown model '{}'", state.model))?;
            (
                model,
                state.messages.clone(),
                state.summary.clone(),
                state.compactions,
            )
        };
        let (reserve, keep) = config.for_model(&model.id);
        let used = estimate_messages(&messages)
            + summary.as_ref().map(|s| s.len() as u64 / 4).unwrap_or(0);
        if !force && used <= model.context_window.saturating_sub(reserve) {
            return Ok(false);
        }
        if compactions >= config.max_per_turn {
            bail!("compaction limit reached for this turn");
        }
        let Some(cut) = find_cut(&messages, keep) else {
            return Ok(false);
        };
        let prefix = &messages[..cut];
        if prefix.is_empty() {
            return Ok(false);
        }
        let tail = messages[cut..].to_vec();
        let tokens_before = used;
        let mut transcript = String::new();
        if let Some(previous) = &summary {
            transcript.push_str("## Previous summary\n");
            transcript.push_str(previous);
            transcript.push_str("\n\n");
        }
        for message in prefix {
            transcript.push_str(&format_message(message));
            transcript.push('\n');
        }
        let transcript = truncate_chars(&transcript, 120_000);
        let request = ProviderRequest {
            model: model.clone(),
            messages: vec![
                Message::system(
                    "You compact an agent conversation. Preserve goal, constraints, progress, key decisions, next steps, critical context, and files read. Be concise and factual.",
                ),
                Message::user(transcript),
            ],
            tools: Vec::new(),
            thinking: "off".into(),
            max_output_tokens: model.max_output_tokens.min(4096),
            purpose: RequestPurpose::Compaction,
        };
        sink.emit(AgentEvent::CompactionStarted {
            reason: if force {
                "overflow".into()
            } else {
                "threshold".into()
            },
            tokens_before,
        });
        let provider = self.provider(&model).await?;
        let response = self
            .provider_with_retry(provider, request, &crate::events::NoopSink, cancel)
            .await?;
        if response.text.trim().is_empty() {
            bail!("compaction produced an empty summary");
        }
        let summary = response.text;
        let tokens_after = estimate_messages(&tail) + (summary.len() as u64 / 4);
        {
            let mut state = session.state.lock().await;
            state.messages = tail;
            state.summary = Some(summary.clone());
            state.loaded_skills.clear();
            state.compactions += 1;
        }
        sink.emit(AgentEvent::CompactionFinished {
            tokens_before,
            tokens_after,
            summary_chars: summary.len(),
        });
        Ok(true)
    }
}

fn parse_skill_command(text: &str) -> (String, Option<(String, String)>) {
    let trimmed = text.trim_start();
    if let Some(rest) = trimmed.strip_prefix("/skill:") {
        let mut parts = rest.splitn(2, char::is_whitespace);
        let name = parts.next().unwrap_or("").trim().to_string();
        let args = parts.next().unwrap_or("").trim_start().to_string();
        if !name.is_empty() {
            return (args, Some((name, String::new())));
        }
    }
    (text.to_string(), None)
}

fn estimate_messages(messages: &[Message]) -> u64 {
    messages.iter().map(Message::estimate_tokens).sum::<u64>() + messages.len() as u64 * 4
}

fn find_cut(messages: &[Message], keep_recent: u64) -> Option<usize> {
    if messages.len() < 2 {
        return None;
    }
    let mut tokens = 0u64;
    let mut cut = messages.len();
    for (idx, message) in messages.iter().enumerate().rev() {
        tokens += message.estimate_tokens();
        if tokens > keep_recent {
            cut = idx;
            break;
        }
    }
    if cut == 0 || cut >= messages.len() {
        return None;
    }
    // Never split a tool result from its assistant tool call.
    while cut > 0 && messages[cut].role == Role::Tool {
        cut -= 1;
    }
    if cut == 0 { None } else { Some(cut) }
}

fn format_message(message: &Message) -> String {
    match message.role {
        Role::System => format!("SYSTEM:\n{}", message.text),
        Role::User => format!("USER:\n{}", message.text),
        Role::Assistant => {
            let mut s = format!("ASSISTANT:\n{}", message.text);
            for call in &message.tool_calls {
                s.push_str(&format!(
                    "\nTOOL_CALL {} {} {}",
                    call.id, call.name, call.arguments
                ));
            }
            s
        }
        Role::Tool => format!(
            "TOOL_RESULT {}:\n{}",
            message.tool_call_id.clone().unwrap_or_default(),
            message.text
        ),
    }
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &text[..end])
}

fn session_path(tools: &ToolRegistry, raw: &str) -> String {
    let path = Path::new(raw);
    if path.is_absolute() {
        raw.to_string()
    } else {
        tools.cwd().join(path).display().to_string()
    }
}
