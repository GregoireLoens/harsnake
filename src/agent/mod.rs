use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::config::{AgentProfile, Config, ModelConfig};
use crate::error::ProviderErrorKind;
use crate::events::{AgentEvent, EventDiff, EventSink, ToolStatus};
use crate::messages::{FinishReason, Message, Role, StopReason, ToolResult};
use crate::providers::{
    Provider, ProviderRequest, ProviderResponse, RequestPurpose, build_provider, tool_kind,
    tool_title,
};
use crate::skills::SkillRegistry;
use crate::subagent::{
    Isolation, MAX_SUBAGENT_DEPTH, MAX_SUBAGENTS_PER_TURN, SpawnRequest, SubagentManager,
    lifecycle_specs, spawn_spec,
};
use crate::tools::{ToolOutcome, ToolRegistry};

pub struct SessionState {
    pub model: String,
    pub thinking: String,
    pub messages: Vec<Message>,
    pub summary: Option<String>,
    pub loaded_skills: HashSet<String>,
    pub compactions: usize,
    pub usage: crate::messages::Usage,
}

pub struct SessionRuntime {
    pub id: String,
    pub cwd: PathBuf,
    pub state: Mutex<SessionState>,
    pub subagents: Option<Arc<SubagentManager>>,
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
                usage: crate::messages::Usage::default(),
            }),
            subagents: None,
        }
    }

    pub fn new_with_manager(
        id: String,
        cwd: PathBuf,
        model: String,
        thinking: String,
        subagents: Arc<SubagentManager>,
    ) -> Self {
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
                usage: crate::messages::Usage::default(),
            }),
            subagents: Some(subagents),
        }
    }

    pub fn with_subagents(mut self, subagents: Arc<SubagentManager>) -> Self {
        self.subagents = Some(subagents);
        self
    }
}

pub struct Agent {
    config: Arc<Config>,
    skills: Arc<SkillRegistry>,
    tools: Arc<ToolRegistry>,
    instructions: bool,
    max_turn_requests: usize,
    providers: Mutex<HashMap<String, Arc<dyn Provider>>>,
    profile: AgentProfile,
    depth: usize,
    allow_subagents: bool,
    subagents: Option<Arc<SubagentManager>>,
    spawned_this_turn: AtomicUsize,
}

impl Agent {
    pub fn new(
        config: Arc<Config>,
        skills: Arc<SkillRegistry>,
        tools: Arc<ToolRegistry>,
        instructions: bool,
    ) -> Self {
        let profile = config
            .agent_profile("general")
            .unwrap_or_else(|_| fallback_profile());
        let subagents =
            SubagentManager::root(config.clone(), skills.clone(), tools.clone(), instructions);
        Self {
            max_turn_requests: config.max_turn_requests,
            config,
            skills,
            tools,
            instructions,
            providers: Mutex::new(HashMap::new()),
            profile,
            depth: 0,
            allow_subagents: true,
            subagents: Some(subagents),
            spawned_this_turn: AtomicUsize::new(0),
        }
    }

    pub fn new_with_profile(
        config: Arc<Config>,
        skills: Arc<SkillRegistry>,
        tools: Arc<ToolRegistry>,
        instructions: bool,
        profile: AgentProfile,
        depth: usize,
    ) -> Self {
        let max_turn_requests = profile
            .max_turn_requests
            .unwrap_or(config.max_turn_requests);
        let allow_subagents = profile.allow_subagents && depth < MAX_SUBAGENT_DEPTH;
        Self {
            max_turn_requests,
            config,
            skills,
            tools,
            instructions,
            providers: Mutex::new(HashMap::new()),
            profile,
            depth,
            allow_subagents,
            subagents: None,
            spawned_this_turn: AtomicUsize::new(0),
        }
    }

    pub fn subagents(&self) -> Option<Arc<SubagentManager>> {
        self.subagents.clone()
    }

    pub fn with_subagents(mut self, subagents: Arc<SubagentManager>) -> Self {
        self.subagents = Some(subagents);
        self
    }

    pub fn profile(&self) -> &AgentProfile {
        &self.profile
    }

    pub fn depth(&self) -> usize {
        self.depth
    }

    pub fn skills(&self) -> &SkillRegistry {
        &self.skills
    }

    async fn provider(&self, model: &ModelConfig) -> Result<Arc<dyn Provider>> {
        if let Some(p) = self.providers.lock().await.get(&model.id) {
            return Ok(p.clone());
        }
        let provider = build_provider(&self.config, model).await?;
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
        cancel_children: bool,
    ) -> Result<StopReason> {
        let result = self
            .run_turn_inner(
                session.clone(),
                user_text,
                forced_skills,
                sink,
                cancel,
                cancel_children,
            )
            .await;
        if result.is_err() {
            if let Some(subagents) = &session.subagents {
                subagents.abort();
            }
        }
        result
    }

    async fn run_turn_inner(
        &self,
        session: Arc<SessionRuntime>,
        user_text: String,
        forced_skills: Vec<String>,
        sink: &dyn EventSink,
        cancel: CancellationToken,
        cancel_children: bool,
    ) -> Result<StopReason> {
        self.spawned_this_turn.store(0, Ordering::SeqCst);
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
                return Ok(self
                    .finish_turn(
                        &session,
                        sink,
                        &cancel,
                        StopReason::Cancelled,
                        cancel_children,
                    )
                    .await);
            }
            if self.max_turn_requests > 0 && request_count >= self.max_turn_requests {
                return Ok(self
                    .finish_turn(
                        &session,
                        sink,
                        &cancel,
                        StopReason::MaxTurnRequests,
                        cancel_children,
                    )
                    .await);
            }
            self.emit_subagent_notifications(&session, sink).await;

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
            if response.usage.input > 0 || response.usage.output > 0 {
                let cost = model
                    .cost
                    .as_ref()
                    .map(|cost| {
                        response.usage.input as f64 / 1_000_000.0 * cost.input
                            + response.usage.output as f64 / 1_000_000.0 * cost.output
                    })
                    .unwrap_or(0.0);
                sink.emit(AgentEvent::TokenUsage {
                    input: response.usage.input,
                    output: response.usage.output,
                    cost,
                });
            }

            {
                let mut state = session.state.lock().await;
                state.usage.add(response.usage);
                state.messages.push(Message::assistant_with_state(
                    response.text.clone(),
                    response.thinking.clone(),
                    response.thinking_signature.clone(),
                    response.provider_items.clone(),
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
                        return Ok(self
                            .finish_turn(
                                &session,
                                sink,
                                &cancel,
                                StopReason::MaxTokens,
                                cancel_children,
                            )
                            .await);
                    }
                    FinishReason::Refusal => {
                        return Ok(self
                            .finish_turn(
                                &session,
                                sink,
                                &cancel,
                                StopReason::Refusal,
                                cancel_children,
                            )
                            .await);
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
                return Ok(self
                    .finish_turn(
                        &session,
                        sink,
                        &cancel,
                        StopReason::EndTurn,
                        cancel_children,
                    )
                    .await);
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

    async fn finish_turn(
        &self,
        session: &Arc<SessionRuntime>,
        sink: &dyn EventSink,
        cancel: &CancellationToken,
        reason: StopReason,
        cancel_children: bool,
    ) -> StopReason {
        if let Some(subagents) = &session.subagents {
            if cancel_children || cancel.is_cancelled() {
                subagents.cancel_all().await;
            } else {
                subagents.wait_all().await;
            }
            self.emit_subagent_notifications(session, sink).await;
            let usage = subagents.total_usage().await;
            if usage.input > 0 || usage.output > 0 {
                sink.emit(AgentEvent::TokenUsage {
                    input: usage.input,
                    output: usage.output,
                    cost: usage.cost,
                });
            }
        }
        sink.emit(AgentEvent::TurnFinished {
            stop_reason: reason.as_str().into(),
        });
        reason
    }

    async fn emit_subagent_notifications(
        &self,
        session: &Arc<SessionRuntime>,
        sink: &dyn EventSink,
    ) {
        let Some(subagents) = &session.subagents else {
            return;
        };
        for notification in subagents.drain_notifications().await {
            let status = match notification.status.as_str() {
                "completed" | "end_turn" | "applied" | "no_changes" => ToolStatus::Completed,
                _ => ToolStatus::Failed,
            };
            sink.emit(AgentEvent::ToolUpdate {
                id: notification.tool_call_id,
                status,
                content: Some(notification.content),
                locations: Vec::new(),
                diff: None,
            });
        }
    }

    fn tool_specs(&self) -> Vec<crate::providers::ToolSpec> {
        let mut specs = self
            .tools
            .specs()
            .into_iter()
            .filter(|spec| self.profile.allows_tool(&spec.name))
            .collect::<Vec<_>>();
        if self.profile.allows_tool("skill") {
            if let Some(skill) = self.skills.tool_spec() {
                specs.push(skill);
            }
        }
        if self.allow_subagents {
            if self.depth < MAX_SUBAGENT_DEPTH {
                specs.push(spawn_spec());
            }
            specs.extend(lifecycle_specs());
        }
        specs
    }

    async fn execute_tool(
        &self,
        session: &Arc<SessionRuntime>,
        call: &crate::messages::ToolCall,
        cancel: &CancellationToken,
    ) -> ToolOutcome {
        if !self.profile.allows_tool(&call.name) {
            return tool_error(format!(
                "tool '{}' is not available to profile '{}'",
                call.name, self.profile.name
            ));
        }
        if matches!(
            call.name.as_str(),
            "spawn_agent"
                | "agent_status"
                | "agent_wait"
                | "agent_cancel"
                | "agent_send"
                | "agent_apply"
                | "agent_list"
        ) {
            return self.execute_subagent_tool(session, call, cancel).await;
        }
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

    async fn execute_subagent_tool(
        &self,
        session: &Arc<SessionRuntime>,
        call: &crate::messages::ToolCall,
        cancel: &CancellationToken,
    ) -> ToolOutcome {
        let Some(manager) = &session.subagents else {
            return tool_error("subagents are not available in this session");
        };
        let result = match call.name.as_str() {
            "spawn_agent" => {
                if !self.allow_subagents || self.depth >= MAX_SUBAGENT_DEPTH {
                    return tool_error("this agent is not allowed to spawn subagents");
                }
                let count = self.spawned_this_turn.fetch_add(1, Ordering::SeqCst) + 1;
                if count > MAX_SUBAGENTS_PER_TURN {
                    return tool_error(format!(
                        "maximum {MAX_SUBAGENTS_PER_TURN} subagents per turn reached"
                    ));
                }
                let args = &call.arguments;
                let prompt = args
                    .get("prompt")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                if prompt.trim().is_empty() {
                    return tool_error("spawn_agent requires a non-empty prompt");
                }
                let description = args
                    .get("description")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("subagent");
                let profile = args
                    .get("agent")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("general");
                let isolation = match Isolation::parse(
                    args.get("isolation").and_then(serde_json::Value::as_str),
                ) {
                    Ok(isolation) => isolation,
                    Err(error) => return tool_error(format!("{error:#}")),
                };
                let request = SpawnRequest {
                    description: description.to_string(),
                    prompt: prompt.to_string(),
                    profile: profile.to_string(),
                    model: args
                        .get("model")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string),
                    thinking: args
                        .get("thinking")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string),
                    isolation,
                    background: args
                        .get("background")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false),
                    apply: args
                        .get("apply")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false),
                    context_files: args
                        .get("context_files")
                        .and_then(serde_json::Value::as_array)
                        .map(|values| {
                            values
                                .iter()
                                .filter_map(serde_json::Value::as_str)
                                .map(str::to_string)
                                .collect()
                        })
                        .unwrap_or_default(),
                };
                let parent_tool_call_id = if request.background {
                    call.id.clone()
                } else {
                    String::new()
                };
                match manager
                    .spawn_with_parent(request, cancel, parent_tool_call_id)
                    .await
                {
                    Ok(outcome) => Ok(outcome.to_tool_content()),
                    Err(error) => Err(format!("{error:#}")),
                }
            }
            "agent_status" => {
                let id = string_arg(&call.arguments, "id");
                manager
                    .status(id)
                    .await
                    .map(|value| value.to_string())
                    .map_err(|error| format!("{error:#}"))
            }
            "agent_wait" => {
                let id = string_arg(&call.arguments, "id");
                let timeout = call
                    .arguments
                    .get("timeout_ms")
                    .and_then(serde_json::Value::as_u64)
                    .map(Duration::from_millis);
                manager
                    .wait(id, timeout)
                    .await
                    .map(|outcome| outcome.to_tool_content())
                    .map_err(|error| format!("{error:#}"))
            }
            "agent_cancel" => {
                let id = string_arg(&call.arguments, "id");
                manager
                    .cancel(id)
                    .await
                    .map(|value| value.to_string())
                    .map_err(|error| format!("{error:#}"))
            }
            "agent_send" => {
                let id = string_arg(&call.arguments, "id");
                let prompt = string_arg(&call.arguments, "prompt");
                manager
                    .send(id, prompt)
                    .await
                    .map(|value| value.to_string())
                    .map_err(|error| format!("{error:#}"))
            }
            "agent_apply" => {
                let id = string_arg(&call.arguments, "id");
                let cleanup = call
                    .arguments
                    .get("cleanup")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true);
                let check_only = call
                    .arguments
                    .get("check_only")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                manager
                    .apply(id, cleanup, check_only)
                    .await
                    .map(|value| value.to_string())
                    .map_err(|error| format!("{error:#}"))
            }
            "agent_list" => Ok(manager.list().await.to_string()),
            _ => Err(format!("unknown subagent tool '{}'", call.name)),
        };
        match result {
            Ok(content) => ToolOutcome {
                content,
                is_error: false,
                locations: Vec::new(),
                diff: None,
            },
            Err(error) => tool_error(format!("{error:#}")),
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
        let (reserve, keep) = config.fit_for_context(&model.id, model.context_window);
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
            thinking: self.config.compaction.thinking.clone(),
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

fn fallback_profile() -> AgentProfile {
    AgentProfile {
        name: "general".into(),
        description: "General implementation worker".into(),
        tools: None,
        model: None,
        thinking: None,
        max_turn_requests: None,
        max_duration_secs: 900,
        allow_subagents: true,
        read_only: false,
    }
}

fn tool_error(message: impl Into<String>) -> ToolOutcome {
    ToolOutcome {
        content: message.into(),
        is_error: true,
        locations: Vec::new(),
        diff: None,
    }
}

fn string_arg<'a>(args: &'a serde_json::Value, name: &str) -> &'a str {
    args.get(name)
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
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
