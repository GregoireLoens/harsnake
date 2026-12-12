use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::{Mutex, Notify, OwnedSemaphorePermit, Semaphore};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::agent::{Agent, SessionRuntime};
use crate::config::{AgentProfile, Config};
use crate::events::{AgentEvent, EventSink};
use crate::messages::{Role, StopReason};
use crate::providers::ToolSpec;
use crate::skills::SkillRegistry;
use crate::tools::ToolRegistry;
use crate::worktree::{self, Worktree};

pub const MAX_ACTIVE_SUBAGENTS: usize = 4;
pub const MAX_SUBAGENTS_PER_TURN: usize = 8;
pub const MAX_SUBAGENT_DEPTH: usize = 2;
pub const MAX_RESULT_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Isolation {
    Shared,
    ReadOnly,
    Worktree,
}

impl Isolation {
    pub fn parse(value: Option<&str>) -> Result<Self> {
        match value.unwrap_or("shared") {
            "shared" => Ok(Self::Shared),
            "read_only" | "read-only" => Ok(Self::ReadOnly),
            "worktree" => Ok(Self::Worktree),
            other => bail!("invalid isolation '{other}'; use shared, read_only or worktree"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SpawnRequest {
    pub description: String,
    pub prompt: String,
    pub profile: String,
    pub model: Option<String>,
    pub thinking: Option<String>,
    pub isolation: Isolation,
    pub background: bool,
    pub apply: bool,
    pub context_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubagentResult {
    pub status: String,
    pub agent: String,
    pub profile: String,
    pub description: String,
    pub model: String,
    pub thinking: String,
    pub text: String,
    pub usage: UsageResult,
    pub tools: u64,
    pub files: Vec<String>,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree: Option<worktree::WorktreeInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applied: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apply_details: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct UsageResult {
    pub input: u64,
    pub output: u64,
    pub total: u64,
    pub cost: f64,
}

pub struct SubagentNotification {
    pub tool_call_id: String,
    pub status: String,
    pub content: String,
}

struct Child {
    id: String,
    description: String,
    parent_tool_call_id: String,
    profile: AgentProfile,
    model: String,
    thinking: String,
    status: String,
    cancel: CancellationToken,
    notify: Arc<Notify>,
    runtime: Arc<SessionRuntime>,
    agent: Arc<Agent>,
    worktree: Option<Worktree>,
    result: Option<SubagentResult>,
    started: Instant,
    usage: Arc<Mutex<UsageResult>>,
    tools: Arc<AtomicU64>,
    files: Arc<Mutex<BTreeSet<String>>>,
    permit: Option<OwnedSemaphorePermit>,
    task: Option<JoinHandle<()>>,
}

struct ManagerState {
    children: BTreeMap<String, Child>,
}

pub struct SubagentManager {
    config: Arc<Config>,
    skills: Arc<SkillRegistry>,
    base_tools: Arc<ToolRegistry>,
    instructions: bool,
    depth: usize,
    limiter: Arc<Semaphore>,
    abort: CancellationToken,
    total_usage: Arc<Mutex<UsageResult>>,
    notifications: Mutex<Vec<SubagentNotification>>,
    state: Mutex<ManagerState>,
}

impl SubagentManager {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: Arc<Config>,
        skills: Arc<SkillRegistry>,
        base_tools: Arc<ToolRegistry>,
        instructions: bool,
        depth: usize,
        limiter: Arc<Semaphore>,
        abort: CancellationToken,
        total_usage: Arc<Mutex<UsageResult>>,
    ) -> Self {
        Self {
            config,
            skills,
            base_tools,
            instructions,
            depth,
            limiter,
            abort,
            total_usage,
            notifications: Mutex::new(Vec::new()),
            state: Mutex::new(ManagerState {
                children: BTreeMap::new(),
            }),
        }
    }

    pub fn root(
        config: Arc<Config>,
        skills: Arc<SkillRegistry>,
        base_tools: Arc<ToolRegistry>,
        instructions: bool,
    ) -> Arc<Self> {
        Arc::new(Self::new(
            config,
            skills,
            base_tools,
            instructions,
            0,
            Arc::new(Semaphore::new(MAX_ACTIVE_SUBAGENTS)),
            CancellationToken::new(),
            Arc::new(Mutex::new(UsageResult::default())),
        ))
    }

    pub fn abort(&self) {
        self.abort.cancel();
    }

    pub fn depth(&self) -> usize {
        self.depth
    }

    pub fn spawn<'a>(
        self: &'a Arc<Self>,
        request: SpawnRequest,
        parent_cancel: &'a CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<SpawnOutcome>> + Send + 'a>> {
        Box::pin(self.spawn_inner(request, parent_cancel, String::new()))
    }

    pub fn spawn_with_parent<'a>(
        self: &'a Arc<Self>,
        request: SpawnRequest,
        parent_cancel: &'a CancellationToken,
        parent_tool_call_id: String,
    ) -> Pin<Box<dyn Future<Output = Result<SpawnOutcome>> + Send + 'a>> {
        Box::pin(self.spawn_inner(request, parent_cancel, parent_tool_call_id))
    }

    async fn spawn_inner(
        self: &Arc<Self>,
        request: SpawnRequest,
        parent_cancel: &CancellationToken,
        parent_tool_call_id: String,
    ) -> Result<SpawnOutcome> {
        if self.depth >= MAX_SUBAGENT_DEPTH {
            bail!("maximum subagent depth ({MAX_SUBAGENT_DEPTH}) reached");
        }
        if request.prompt.trim().is_empty() {
            bail!("spawn_agent prompt must not be empty");
        }
        let profile = self.config.agent_profile(&request.profile)?;
        let model_id = request
            .model
            .clone()
            .or_else(|| profile.model.clone())
            .unwrap_or_else(|| self.config.default_model.clone());
        let model = self
            .config
            .model(&model_id)
            .cloned()
            .with_context(|| format!("unknown subagent model '{model_id}'"))?;
        let thinking = request
            .thinking
            .clone()
            .or_else(|| profile.thinking.clone())
            .unwrap_or_else(|| model.effective_default_thinking(&self.config.default_thinking));
        if !model.supports_thinking(&thinking) {
            bail!(
                "thinking '{}' is not supported by model '{}'; supported: {}",
                thinking,
                model.id,
                model.thinking.levels.join(", ")
            );
        }
        let permit = self.limiter.clone().try_acquire_owned().map_err(|_| {
            anyhow::anyhow!("maximum {MAX_ACTIVE_SUBAGENTS} active subagents reached")
        })?;

        let id = format!("sub_{}", ulid::Ulid::new());
        let mut isolation = request.isolation;
        if profile.read_only && isolation != Isolation::Worktree {
            isolation = Isolation::ReadOnly;
        }
        if request.background && isolation == Isolation::Shared && !profile.read_only {
            isolation = Isolation::Worktree;
        }
        let mut worktree = None;
        let cwd = match isolation {
            Isolation::Worktree => {
                let tree = worktree::create(self.base_tools.cwd(), &id)
                    .await
                    .context("creating subagent git worktree")?;
                let path = PathBuf::from(&tree.info.path);
                worktree = Some(tree);
                path
            }
            _ => self.base_tools.cwd().to_path_buf(),
        };

        let mut profile = profile;
        if isolation == Isolation::ReadOnly {
            profile.read_only = true;
            if profile.tools.is_none() {
                profile.tools = Some(vec![
                    "read_file".into(),
                    "glob".into(),
                    "grep".into(),
                    "skill".into(),
                ]);
            }
        }
        let tools = Arc::new(
            self.base_tools
                .rebase(cwd.clone())
                .with_allowed_tools(profile.tools.clone()),
        );
        let usage = Arc::new(Mutex::new(UsageResult::default()));
        let tools_count = Arc::new(AtomicU64::new(0));
        let files = Arc::new(Mutex::new(BTreeSet::new()));

        let child_manager = Arc::new(SubagentManager::new(
            self.config.clone(),
            self.skills.clone(),
            tools.clone(),
            self.instructions,
            self.depth + 1,
            self.limiter.clone(),
            self.abort.clone(),
            self.total_usage.clone(),
        ));
        let runtime = Arc::new(SessionRuntime::new_with_manager(
            format!("sess_{}", ulid::Ulid::new()),
            cwd,
            model.id.clone(),
            thinking.clone(),
            child_manager,
        ));
        let agent = Arc::new(Agent::new_with_profile(
            self.config.clone(),
            self.skills.clone(),
            tools,
            self.instructions,
            profile.clone(),
            self.depth + 1,
        ));

        let cancel = CancellationToken::new();
        let notify = Arc::new(Notify::new());
        let child = Child {
            id: id.clone(),
            description: request.description.clone(),
            parent_tool_call_id,
            profile,
            model: model.id.clone(),
            thinking: thinking.clone(),
            status: "queued".into(),
            cancel: cancel.clone(),
            notify: notify.clone(),
            runtime: runtime.clone(),
            agent: agent.clone(),
            worktree: worktree.clone(),
            result: None,
            started: Instant::now(),
            usage: usage.clone(),
            tools: tools_count.clone(),
            files: files.clone(),
            permit: Some(permit),
            task: None,
        };
        self.state.lock().await.children.insert(id.clone(), child);

        let manager = self.clone();
        let child_id = id.clone();
        let prompt = request.prompt.clone();
        let context = request.context_files.clone();
        let parent = parent_cancel.clone();
        let background = request.background;
        let apply = request.apply;
        let task = tokio::spawn(async move {
            manager
                .run_child(child_id, prompt, context, parent, apply)
                .await;
        });
        if let Some(child) = self.state.lock().await.children.get_mut(&id) {
            child.task = Some(task);
        }

        if background {
            return Ok(SpawnOutcome {
                agent_id: id,
                status: "running".into(),
                result: None,
            });
        }
        self.wait(&id, None).await
    }

    async fn run_child(
        &self,
        id: String,
        prompt: String,
        context_files: Vec<String>,
        parent_cancel: CancellationToken,
        apply: bool,
    ) {
        let (
            agent,
            runtime,
            cancel,
            notify,
            started,
            usage,
            tools,
            files,
            max_duration,
            profile_name,
            description,
            model_id,
            thinking,
        ) = {
            let mut state = self.state.lock().await;
            let Some(child) = state.children.get_mut(&id) else {
                return;
            };
            child.status = "running".into();
            (
                child.agent.clone(),
                child.runtime.clone(),
                child.cancel.clone(),
                child.notify.clone(),
                child.started,
                child.usage.clone(),
                child.tools.clone(),
                child.files.clone(),
                child.profile.max_duration_secs,
                child.profile.name.clone(),
                child.description.clone(),
                child.model.clone(),
                child.thinking.clone(),
            )
        };
        notify.notify_waiters();
        let mut prompt = prompt;
        if !context_files.is_empty() {
            prompt.push_str("\n\nContext files (read them with the available tools if needed):\n");
            for path in context_files {
                prompt.push_str("- ");
                prompt.push_str(&path);
                prompt.push('\n');
            }
        }
        let sink = ChildSink {
            usage: usage.clone(),
            tools: tools.clone(),
            files: files.clone(),
        };
        let deadline = tokio::time::sleep(Duration::from_secs(max_duration.max(1)));
        tokio::pin!(deadline);
        let run = agent.run_turn(
            runtime.clone(),
            prompt,
            Vec::new(),
            &sink,
            cancel.clone(),
            false,
        );
        tokio::pin!(run);
        let abort = self.abort.clone();
        let outcome = tokio::select! {
            _ = abort.cancelled() => {
                cancel.cancel();
                match run.await {
                    Ok(_) => Err(anyhow::anyhow!("cancelled")),
                    Err(error) => Err(error),
                }
            }
            _ = parent_cancel.cancelled() => {
                cancel.cancel();
                match run.await {
                    Ok(_) => Err(anyhow::anyhow!("cancelled by parent")),
                    Err(error) => Err(error),
                }
            }
            _ = cancel.cancelled() => {
                match run.await {
                    Ok(_) => Err(anyhow::anyhow!("cancelled")),
                    Err(error) => Err(error),
                }
            }
            _ = &mut deadline => {
                cancel.cancel();
                Err(anyhow::anyhow!("subagent timed out after {max_duration}s"))
            }
            result = &mut run => result,
        };

        let mut worktree = {
            let state = self.state.lock().await;
            state
                .children
                .get(&id)
                .and_then(|child| child.worktree.clone())
        };
        if let Some(tree) = &mut worktree {
            let changed = worktree::commit_if_changed(tree, &id)
                .await
                .unwrap_or(false);
            if !changed && !apply {
                let _ = worktree::remove(tree).await;
                worktree = None;
            }
        }
        {
            let mut state = self.state.lock().await;
            if let Some(child) = state.children.get_mut(&id) {
                child.worktree = worktree.clone();
            }
        }
        let text = last_assistant_text(&runtime).await;
        let mut usage_snapshot = usage.lock().await.clone();
        if let Some(cost) = self
            .config
            .model(&model_id)
            .and_then(|model| model.cost.as_ref())
        {
            usage_snapshot.cost = usage_snapshot.input as f64 / 1_000_000.0 * cost.input
                + usage_snapshot.output as f64 / 1_000_000.0 * cost.output;
        }
        {
            let mut total = self.total_usage.lock().await;
            total.input += usage_snapshot.input;
            total.output += usage_snapshot.output;
            total.total += usage_snapshot.total;
            total.cost += usage_snapshot.cost;
        }
        let files_snapshot = files.lock().await.iter().cloned().collect::<Vec<_>>();
        let (status, error) = match &outcome {
            Ok(StopReason::EndTurn) => ("completed".to_string(), None),
            Ok(reason) => (reason.as_str().to_string(), None),
            Err(error) => ("failed".to_string(), Some(format!("{error:#}"))),
        };
        let mut applied = None;
        let mut apply_details = None;
        if apply && status == "completed" {
            if let Some(tree) = &worktree {
                match worktree::apply(tree).await {
                    Ok(worktree::ApplyOutcome::Applied) => {
                        applied = Some("applied".into());
                        let _ = worktree::remove(tree).await;
                    }
                    Ok(worktree::ApplyOutcome::NoChanges) => {
                        applied = Some("no_changes".into());
                        let _ = worktree::remove(tree).await;
                    }
                    Ok(worktree::ApplyOutcome::Conflict { message }) => {
                        applied = Some("apply_conflict".into());
                        apply_details = Some(message);
                    }
                    Err(error) => {
                        applied = Some("apply_failed".into());
                        apply_details = Some(format!("{error:#}"));
                    }
                }
            }
        }
        let result = SubagentResult {
            status,
            agent: id.clone(),
            profile: profile_name,
            description,
            model: model_id,
            thinking,
            text: truncate_text(&text, MAX_RESULT_BYTES),
            usage: usage_snapshot,
            tools: tools.load(Ordering::SeqCst),
            files: files_snapshot,
            duration_ms: started.elapsed().as_millis() as u64,
            error,
            worktree: worktree.map(|tree| tree.info),
            applied,
            apply_details,
        };
        let notification = {
            let mut state = self.state.lock().await;
            let mut notification = None;
            if let Some(child) = state.children.get_mut(&id) {
                child.status = result.status.clone();
                if !child.parent_tool_call_id.is_empty() {
                    notification = Some(SubagentNotification {
                        tool_call_id: child.parent_tool_call_id.clone(),
                        status: result.status.clone(),
                        content: truncate_text(
                            &format!(
                                "Subagent {}: {}\n{}",
                                child.description, result.status, result.text
                            ),
                            MAX_RESULT_BYTES,
                        ),
                    });
                }
                child.result = Some(result);
                child.permit = None;
                child.notify.notify_waiters();
            }
            notification
        };
        if let Some(notification) = notification {
            self.notifications.lock().await.push(notification);
        }
    }

    pub async fn drain_notifications(&self) -> Vec<SubagentNotification> {
        std::mem::take(&mut *self.notifications.lock().await)
    }

    pub async fn wait(&self, id: &str, timeout: Option<Duration>) -> Result<SpawnOutcome> {
        let notify = {
            let state = self.state.lock().await;
            let child = state
                .children
                .get(id)
                .with_context(|| format!("unknown subagent '{id}'"))?;
            if let Some(result) = &child.result {
                return Ok(SpawnOutcome {
                    agent_id: id.to_string(),
                    status: result.status.clone(),
                    result: Some(result.clone()),
                });
            }
            child.notify.clone()
        };
        let wait_for_result = async {
            loop {
                let notified = notify.notified();
                {
                    let state = self.state.lock().await;
                    let child = state
                        .children
                        .get(id)
                        .with_context(|| format!("unknown subagent '{id}'"))?;
                    if let Some(result) = &child.result {
                        return Ok(SpawnOutcome {
                            agent_id: id.to_string(),
                            status: result.status.clone(),
                            result: Some(result.clone()),
                        });
                    }
                }
                notified.await;
            }
        };
        match timeout {
            Some(timeout) => match tokio::time::timeout(timeout, wait_for_result).await {
                Ok(result) => result,
                Err(_) => Ok(SpawnOutcome {
                    agent_id: id.to_string(),
                    status: "timeout".into(),
                    result: None,
                }),
            },
            None => wait_for_result.await,
        }
    }

    pub async fn status(&self, id: &str) -> Result<Value> {
        let state = self.state.lock().await;
        let child = state
            .children
            .get(id)
            .with_context(|| format!("unknown subagent '{id}'"))?;
        Ok(child_json(child))
    }

    pub async fn list(&self) -> Value {
        let state = self.state.lock().await;
        json!({
            "subagents": state.children.values().map(child_json).collect::<Vec<_>>()
        })
    }

    pub async fn cancel(&self, id: &str) -> Result<Value> {
        let state = self.state.lock().await;
        let child = state
            .children
            .get(id)
            .with_context(|| format!("unknown subagent '{id}'"))?;
        child.cancel.cancel();
        child.notify.notify_waiters();
        Ok(json!({"agent": id, "status": "cancelled"}))
    }

    pub fn send<'a>(
        self: &'a Arc<Self>,
        id: &'a str,
        prompt: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Value>> + Send + 'a>> {
        Box::pin(self.send_inner(id, prompt))
    }

    async fn send_inner(self: &Arc<Self>, id: &str, prompt: &str) -> Result<Value> {
        let permit = self.limiter.clone().try_acquire_owned().map_err(|_| {
            anyhow::anyhow!("maximum {MAX_ACTIVE_SUBAGENTS} active subagents reached")
        })?;
        let (agent, runtime, cancel, notify, usage, tools, files, max_duration, worktree, model_id) = {
            let mut state = self.state.lock().await;
            let child = state
                .children
                .get_mut(id)
                .with_context(|| format!("unknown subagent '{id}'"))?;
            if child.status == "running" || child.status == "queued" {
                bail!("subagent '{id}' is still running");
            }
            child.status = "running".into();
            child.result = None;
            child.cancel = CancellationToken::new();
            child.permit = Some(permit);
            child.notify.notify_waiters();
            (
                child.agent.clone(),
                child.runtime.clone(),
                child.cancel.clone(),
                child.notify.clone(),
                child.usage.clone(),
                child.tools.clone(),
                child.files.clone(),
                child.profile.max_duration_secs,
                child.worktree.clone(),
                child.model.clone(),
            )
        };
        let manager = self.clone();
        let id = id.to_string();
        let response_id = id.clone();
        let prompt = prompt.to_string();
        let sink = ChildSink {
            usage,
            tools,
            files,
        };
        let notify_done = notify.clone();
        tokio::spawn(async move {
            let sink = sink;
            let run = agent.run_turn(
                runtime.clone(),
                prompt,
                Vec::new(),
                &sink,
                cancel.clone(),
                false,
            );
            tokio::pin!(run);
            let deadline = tokio::time::sleep(Duration::from_secs(max_duration.max(1)));
            tokio::pin!(deadline);
            let outcome = tokio::select! {
                _ = cancel.cancelled() => run.await.map_err(|e| format!("{e:#}")),
                _ = &mut deadline => {
                    cancel.cancel();
                    Err("timeout".to_string())
                }
                result = &mut run => result.map_err(|e| format!("{e:#}")),
            };
            let text = last_assistant_text(&runtime).await;
            let mut worktree = worktree;
            if let Some(tree) = &mut worktree {
                let _ = worktree::commit_if_changed(tree, &id).await;
            }
            let mut usage_snapshot = sink_usage(&sink);
            if let Some(cost) = manager
                .config
                .model(&model_id)
                .and_then(|model| model.cost.as_ref())
            {
                usage_snapshot.cost = usage_snapshot.input as f64 / 1_000_000.0 * cost.input
                    + usage_snapshot.output as f64 / 1_000_000.0 * cost.output;
            }
            {
                let mut total = manager.total_usage.lock().await;
                total.input += usage_snapshot.input;
                total.output += usage_snapshot.output;
                total.total += usage_snapshot.total;
                total.cost += usage_snapshot.cost;
            }
            let files_snapshot = sink_files(&sink);
            let (status, error) = match &outcome {
                Ok(StopReason::EndTurn) => ("completed".to_string(), None),
                Ok(reason) => (reason.as_str().to_string(), None),
                Err(error) => ("failed".to_string(), Some(error.clone())),
            };
            let mut state = manager.state.lock().await;
            if let Some(child) = state.children.get_mut(&id) {
                child.status = status.clone();
                child.worktree = worktree.clone();
                child.result = Some(SubagentResult {
                    status,
                    agent: id.clone(),
                    profile: child.profile.name.clone(),
                    description: child.description.clone(),
                    model: child.model.clone(),
                    thinking: child.thinking.clone(),
                    text: truncate_text(&text, MAX_RESULT_BYTES),
                    usage: usage_snapshot,
                    tools: 0,
                    files: files_snapshot,
                    duration_ms: child.started.elapsed().as_millis() as u64,
                    error,
                    worktree: worktree.as_ref().map(|tree| tree.info.clone()),
                    applied: None,
                    apply_details: None,
                });
                child.permit = None;
                child.notify.notify_waiters();
            }
            notify_done.notify_waiters();
        });
        Ok(json!({"agent": response_id, "status": "running"}))
    }

    pub async fn apply(&self, id: &str, cleanup: bool, check_only: bool) -> Result<Value> {
        let (worktree, status) = {
            let state = self.state.lock().await;
            let child = state
                .children
                .get(id)
                .with_context(|| format!("unknown subagent '{id}'"))?;
            (child.worktree.clone(), child.status.clone())
        };
        let Some(tree) = worktree else {
            return Ok(
                json!({"agent": id, "status": "not_ready", "message": "subagent has no worktree"}),
            );
        };
        if status != "completed" {
            return Ok(
                json!({"agent": id, "status": "not_ready", "message": format!("subagent status is {status}")}),
            );
        }
        if check_only {
            let diff = worktree::patch(&tree).await?;
            return Ok(json!({
                "agent": id,
                "status": if diff.trim().is_empty() { "no_changes" } else { "ready" },
                "diff": truncate_text(&diff, MAX_RESULT_BYTES)
            }));
        }
        let outcome = worktree::apply(&tree).await?;
        let result = match outcome {
            worktree::ApplyOutcome::Applied => {
                if cleanup {
                    let _ = worktree::remove(&tree).await;
                }
                json!({"agent": id, "status": "applied"})
            }
            worktree::ApplyOutcome::NoChanges => {
                if cleanup {
                    let _ = worktree::remove(&tree).await;
                }
                json!({"agent": id, "status": "no_changes"})
            }
            worktree::ApplyOutcome::Conflict { message } => json!({
                "agent": id,
                "status": "conflict",
                "message": message,
                "worktree": tree.info
            }),
        };
        Ok(result)
    }

    pub async fn wait_all(&self) {
        let ids = {
            let state = self.state.lock().await;
            state.children.keys().cloned().collect::<Vec<_>>()
        };
        for id in ids {
            let _ = self.wait(&id, None).await;
        }
    }

    pub async fn cancel_all(&self) {
        self.abort.cancel();
        let state = self.state.lock().await;
        for child in state.children.values() {
            if child.result.is_none() {
                child.cancel.cancel();
                child.notify.notify_waiters();
            }
        }
    }

    pub async fn has_active(&self) -> bool {
        self.state
            .lock()
            .await
            .children
            .values()
            .any(|child| child.result.is_none())
    }

    pub async fn total_usage(&self) -> UsageResult {
        self.total_usage.lock().await.clone()
    }
}

#[derive(Debug, Clone)]
pub struct SpawnOutcome {
    pub agent_id: String,
    pub status: String,
    pub result: Option<SubagentResult>,
}

impl SpawnOutcome {
    pub fn to_tool_content(&self) -> String {
        let Some(result) = &self.result else {
            return json!({"agent": self.agent_id, "status": self.status}).to_string();
        };
        let serialized = serde_json::to_string_pretty(result)
            .unwrap_or_else(|_| format!("{{\"status\":\"{}\"}}", self.status));
        if serialized.len() <= MAX_RESULT_BYTES {
            return serialized;
        }
        let mut value = serde_json::to_value(result).unwrap_or_else(|_| json!({}));
        value["text"] = json!(truncate_text(&result.text, MAX_RESULT_BYTES / 2));
        value["truncated"] = json!(true);
        if let Some(files) = value.get_mut("files").and_then(Value::as_array_mut) {
            files.truncate(50);
        }
        let serialized = serde_json::to_string_pretty(&value).unwrap_or_default();
        if serialized.len() <= MAX_RESULT_BYTES {
            serialized
        } else {
            json!({
                "status": result.status,
                "agent": result.agent,
                "model": result.model,
                "thinking": result.thinking,
                "text": truncate_text(&result.text, 2048),
                "usage": result.usage,
                "truncated": true
            })
            .to_string()
        }
    }
}

fn child_json(child: &Child) -> Value {
    match &child.result {
        Some(result) => serde_json::to_value(result).unwrap_or_default(),
        None => json!({
            "agent": child.id,
            "status": child.status,
            "profile": child.profile.name,
            "description": child.description,
            "model": child.model,
            "thinking": child.thinking,
            "duration_ms": child.started.elapsed().as_millis() as u64,
            "worktree": child.worktree.as_ref().map(|tree| &tree.info)
        }),
    }
}

async fn last_assistant_text(runtime: &SessionRuntime) -> String {
    let state = runtime.state.lock().await;
    state
        .messages
        .iter()
        .rev()
        .find(|message| message.role == Role::Assistant && !message.text.trim().is_empty())
        .map(|message| message.text.clone())
        .unwrap_or_default()
}

struct ChildSink {
    usage: Arc<Mutex<UsageResult>>,
    tools: Arc<AtomicU64>,
    files: Arc<Mutex<BTreeSet<String>>>,
}

impl EventSink for ChildSink {
    fn emit(&self, event: AgentEvent) {
        match event {
            AgentEvent::Usage { .. } => {}
            AgentEvent::TokenUsage {
                input,
                output,
                cost: _,
            } => {
                if let Ok(mut usage) = self.usage.try_lock() {
                    usage.input += input;
                    usage.output += output;
                    usage.total += input + output;
                }
            }
            AgentEvent::ToolCall { name, input, .. } => {
                self.tools.fetch_add(1, Ordering::SeqCst);
                if matches!(name.as_str(), "write_file" | "edit_file") {
                    if let Some(path) = input.get("path").and_then(Value::as_str) {
                        if let Ok(mut files) = self.files.try_lock() {
                            files.insert(path.to_string());
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn sink_usage(sink: &ChildSink) -> UsageResult {
    sink.usage
        .try_lock()
        .map(|usage| usage.clone())
        .unwrap_or_default()
}

fn sink_files(sink: &ChildSink) -> Vec<String> {
    sink.files
        .try_lock()
        .map(|files| files.iter().cloned().collect())
        .unwrap_or_default()
}

fn truncate_text(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...\n[truncated at {} bytes]", &text[..end], max)
}

pub fn spawn_spec() -> ToolSpec {
    ToolSpec {
        name: "spawn_agent".into(),
        description: "Delegate a task to a subagent with a fresh context. Use explore for read-only investigation and general for implementation. Blocking by default; set background=true to receive an id immediately.".into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "description": {"type": "string"},
                "prompt": {"type": "string"},
                "agent": {"type": "string", "default": "general"},
                "model": {"type": "string"},
                "thinking": {"type": "string", "enum": crate::config::THINKING_LEVELS},
                "isolation": {"type": "string", "enum": ["shared", "read_only", "worktree"]},
                "background": {"type": "boolean"},
                "apply": {"type": "boolean"},
                "context_files": {"type": "array", "items": {"type": "string"}}
            },
            "required": ["description", "prompt"]
        }),
    }
}

pub fn lifecycle_specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "agent_status".into(),
            description: "Return the status and result of a subagent by id.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {"id": {"type": "string"}},
                "required": ["id"]
            }),
        },
        ToolSpec {
            name: "agent_wait".into(),
            description: "Wait for a subagent to finish and return its result. Use timeout_ms to bound the wait.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "timeout_ms": {"type": "integer", "minimum": 1}
                },
                "required": ["id"]
            }),
        },
        ToolSpec {
            name: "agent_cancel".into(),
            description: "Cancel a running subagent.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {"id": {"type": "string"}},
                "required": ["id"]
            }),
        },
        ToolSpec {
            name: "agent_send".into(),
            description: "Send a follow-up prompt to a completed or idle subagent.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "prompt": {"type": "string"}
                },
                "required": ["id", "prompt"]
            }),
        },
        ToolSpec {
            name: "agent_apply".into(),
            description: "Apply a completed subagent worktree directly into the parent working tree. Does not create a commit. Conflicts are atomic and keep the worktree.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "cleanup": {"type": "boolean"},
                    "check_only": {"type": "boolean"}
                },
                "required": ["id"]
            }),
        },
        ToolSpec {
            name: "agent_list".into(),
            description: "List subagents and their statuses.".into(),
            input_schema: json!({"type": "object", "properties": {}}),
        },
    ]
}
