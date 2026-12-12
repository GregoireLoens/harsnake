use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Mutex, mpsc};
use tokio_util::sync::CancellationToken;

use crate::agent::{Agent, SessionRuntime};
use crate::config::Config;
use crate::events::{AgentEvent, EventDiff, EventSink, ToolLocation};
use crate::mcp::{McpManager, parse_acp_servers};
use crate::messages::StopReason;
use crate::skills::SkillRegistry;
use crate::tools::ToolRegistry;

struct ServerState {
    initialized: AtomicBool,
    compaction_supported: AtomicBool,
}

struct AcpSession {
    id: String,
    agent: Arc<Agent>,
    runtime: Arc<SessionRuntime>,
    cancel: Mutex<Option<CancellationToken>>,
    compaction_supported: bool,
}

struct AcpServer {
    config: Arc<Config>,
    skills: Arc<SkillRegistry>,
    state: Arc<ServerState>,
    sessions: Mutex<HashMap<String, Arc<AcpSession>>>,
    tx: mpsc::UnboundedSender<Value>,
}

pub async fn run(cwd: PathBuf) -> Result<()> {
    let cwd = cwd.canonicalize().unwrap_or(cwd);
    let config = Arc::new(Config::load(&cwd)?);
    let skills = Arc::new(SkillRegistry::discover(&config.skills, &cwd)?);
    let (tx, rx) = mpsc::unbounded_channel::<Value>();
    let writer = tokio::spawn(writer_task(rx));
    let server = Arc::new(AcpServer {
        config,
        skills,
        state: Arc::new(ServerState {
            initialized: AtomicBool::new(false),
            compaction_supported: AtomicBool::new(false),
        }),
        sessions: Mutex::new(HashMap::new()),
        tx,
    });
    let stdin = tokio::io::stdin();
    let mut lines = BufReader::new(stdin).lines();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                let _ =
                    server
                        .tx
                        .send(rpc_error(Value::Null, -32700, &format!("parse error: {e}")));
                continue;
            }
        };
        let method = value
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let params = value.get("params").cloned().unwrap_or(Value::Null);
        if let Some(id) = value.get("id").cloned() {
            match server.handle_request(id.clone(), &method, params).await {
                Ok((response, notes)) => {
                    if !response.is_null() {
                        let _ = server.tx.send(response);
                    }
                    for note in notes {
                        let _ = server.tx.send(note);
                    }
                }
                Err((code, message)) => {
                    let _ = server.tx.send(rpc_error(id, code, &message));
                }
            }
        } else {
            server.handle_notification(&method, params).await;
        }
    }
    // Cancel active turns and give the writer a chance to flush.
    {
        let sessions = server.sessions.lock().await;
        for session in sessions.values() {
            if let Some(token) = session.cancel.lock().await.take() {
                token.cancel();
            }
        }
    }
    drop(server);
    let _ = writer.await;
    Ok(())
}

async fn writer_task(mut rx: mpsc::UnboundedReceiver<Value>) {
    let mut stdout = tokio::io::stdout();
    while let Some(value) = rx.recv().await {
        let Ok(mut line) = serde_json::to_vec(&value) else {
            continue;
        };
        line.push(b'\n');
        if stdout.write_all(&line).await.is_err() {
            break;
        }
        let _ = stdout.flush().await;
    }
}

impl AcpServer {
    async fn handle_request(
        self: &Arc<Self>,
        id: Value,
        method: &str,
        params: Value,
    ) -> std::result::Result<(Value, Vec<Value>), (i64, String)> {
        if !self.state.initialized.load(Ordering::SeqCst) && method != "initialize" {
            return Err((-32600, "initialize must be called first".into()));
        }
        match method {
            "initialize" => {
                let capabilities = params
                    .get("clientCapabilities")
                    .cloned()
                    .unwrap_or(Value::Null);
                let compaction = capabilities
                    .get("session")
                    .and_then(|s| s.get("compaction"))
                    .is_some();
                self.state
                    .compaction_supported
                    .store(compaction, Ordering::SeqCst);
                self.state.initialized.store(true, Ordering::SeqCst);
                Ok((
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "protocolVersion": 1,
                            "agentCapabilities": {
                                "loadSession": false,
                                "promptCapabilities": {
                                    "image": false,
                                    "audio": false,
                                    "embeddedContext": false
                                },
                                "mcpCapabilities": {"http": true}
                            },
                            "agentInfo": {
                                "name": "harsnake",
                                "title": "Harsnake",
                                "version": env!("CARGO_PKG_VERSION")
                            },
                            "authMethods": []
                        }
                    }),
                    Vec::new(),
                ))
            }
            "session/new" => {
                let cwd = params
                    .get("cwd")
                    .and_then(Value::as_str)
                    .ok_or((-32602, "session/new requires cwd".to_string()))?;
                let cwd = PathBuf::from(cwd);
                let cwd = cwd
                    .canonicalize()
                    .map_err(|e| (-32602, format!("invalid cwd: {e}")))?;
                let session_servers = parse_acp_servers(
                    params
                        .get("mcpServers")
                        .unwrap_or(&Value::Array(Vec::new())),
                )
                .map_err(|e| (-32602, e))?;
                let mcp = McpManager::connect(&self.config.mcp, session_servers)
                    .await
                    .map_err(|e| (-32602, e.to_string()))?;
                let model = self
                    .config
                    .resolved_default_model()
                    .map_err(|e| (-32603, e.to_string()))?
                    .clone();
                let thinking = model.effective_default_thinking(&self.config.default_thinking);
                let tools = Arc::new(
                    ToolRegistry::new(cwd.clone())
                        .with_skill_roots(
                            self.skills.roots().to_vec(),
                            self.config.skills.allow_write,
                        )
                        .with_mcp(mcp),
                );
                let agent = Arc::new(Agent::new(
                    self.config.clone(),
                    self.skills.clone(),
                    tools,
                    true,
                ));
                let runtime = Arc::new(
                    SessionRuntime::new(
                        format!("sess_{}", ulid::Ulid::new()),
                        cwd.clone(),
                        model.id.clone(),
                        thinking.clone(),
                    )
                    .with_subagents(agent.subagents().expect("root agent has subagents")),
                );
                let session = Arc::new(AcpSession {
                    id: runtime.id.clone(),
                    agent,
                    runtime,
                    cancel: Mutex::new(None),
                    compaction_supported: self.state.compaction_supported.load(Ordering::SeqCst),
                });
                self.sessions
                    .lock()
                    .await
                    .insert(session.id.clone(), session.clone());
                let notes = self.commands_update(&session);
                Ok((
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "sessionId": session.id,
                            "configOptions": config_options(&self.config, &session).await
                        }
                    }),
                    notes,
                ))
            }
            "session/set_config_option" => {
                let session_id = params
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let session = self
                    .session(session_id)
                    .await
                    .ok_or((-32002, format!("unknown session '{session_id}'")))?;
                let config_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                let value = params.get("value").cloned().unwrap_or(Value::Null);
                let value = value
                    .as_str()
                    .ok_or((-32602, "config value must be a string".to_string()))?;
                {
                    let mut state = session.runtime.state.lock().await;
                    match config_id {
                        "model" => {
                            let model = self
                                .config
                                .model(value)
                                .ok_or((-32602, format!("unknown model '{value}'")))?;
                            state.model = model.id.clone();
                            if !model.supports_thinking(&state.thinking) {
                                state.thinking =
                                    model.effective_default_thinking(&self.config.default_thinking);
                            }
                        }
                        "thought_level" => {
                            let model = self
                                .config
                                .model(&state.model)
                                .ok_or((-32603, "session model is invalid".to_string()))?;
                            if !model.supports_thinking(value) {
                                return Err((
                                    -32602,
                                    format!(
                                        "thinking '{}' is not supported by model '{}'",
                                        value, model.id
                                    ),
                                ));
                            }
                            state.thinking = value.to_string();
                        }
                        other => return Err((-32602, format!("unknown config option '{other}'"))),
                    }
                }
                Ok((
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {"configOptions": config_options(&self.config, &session).await}
                    }),
                    Vec::new(),
                ))
            }
            "session/prompt" => {
                let session_id = params
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let session = self
                    .session(session_id)
                    .await
                    .ok_or((-32002, format!("unknown session '{session_id}'")))?;
                let prompt = prompt_text(&params).map_err(|e| (-32602, e))?;
                if prompt.trim().is_empty() {
                    return Err((-32602, "prompt is empty".into()));
                }
                if let Some(name) = skill_command_name(&prompt) {
                    if session.agent.skills().find(name).is_none() {
                        return Err((-32602, format!("unknown skill '{name}'")));
                    }
                }
                {
                    let mut cancel = session.cancel.lock().await;
                    if cancel.is_some() {
                        return Err((-32602, "turn already in progress".into()));
                    }
                    *cancel = Some(CancellationToken::new());
                }
                let token = session.cancel.lock().await.clone().unwrap();
                let tx = self.tx.clone();
                let session_clone = session.clone();
                tokio::spawn(async move {
                    let sink = AcpSink {
                        tx: tx.clone(),
                        session_id: session_clone.id.clone(),
                        compaction_supported: session_clone.compaction_supported,
                        compaction_id: Mutex::new(None),
                    };
                    let result = session_clone
                        .agent
                        .run_turn(
                            session_clone.runtime.clone(),
                            prompt,
                            Vec::new(),
                            &sink,
                            token.clone(),
                            false,
                        )
                        .await;
                    *session_clone.cancel.lock().await = None;
                    let response = match result {
                        Ok(stop) => json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {"stopReason": stop.as_str()}
                        }),
                        Err(_e) if token.is_cancelled() => json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {"stopReason": StopReason::Cancelled.as_str()}
                        }),
                        Err(e) => {
                            let message = format!("{e:#}");
                            let code = if message.to_lowercase().contains("auth")
                                || message.contains("HTTP 401")
                                || message.contains("HTTP 403")
                            {
                                -32000
                            } else {
                                -32603
                            };
                            rpc_error(id, code, &message)
                        }
                    };
                    let _ = tx.send(response);
                });
                Ok((Value::Null, Vec::new()))
            }
            "session/cancel" => {
                // ACP uses a notification for cancel; tolerate a request too.
                self.cancel_session(&params).await;
                Ok((
                    json!({"jsonrpc": "2.0", "id": id, "result": {}}),
                    Vec::new(),
                ))
            }
            other => Err((-32601, format!("method not found: {other}"))),
        }
    }

    async fn handle_notification(&self, method: &str, params: Value) {
        match method {
            "session/cancel" => self.cancel_session(&params).await,
            "$/cancelRequest" => {}
            _ => {}
        }
    }

    async fn cancel_session(&self, params: &Value) {
        let session_id = params
            .get("sessionId")
            .and_then(Value::as_str)
            .unwrap_or("");
        if let Some(session) = self.session(session_id).await {
            if let Some(token) = session.cancel.lock().await.take() {
                token.cancel();
            }
        }
    }

    async fn session(&self, id: &str) -> Option<Arc<AcpSession>> {
        self.sessions.lock().await.get(id).cloned()
    }

    fn commands_update(&self, session: &AcpSession) -> Vec<Value> {
        if self.skills.is_empty() {
            return Vec::new();
        }
        let commands = self
            .skills
            .skills()
            .iter()
            .map(|skill| {
                json!({
                    "name": format!("skill:{}", skill.name),
                    "description": skill.description,
                    "input": {"hint": "arguments for the skill"}
                })
            })
            .collect::<Vec<_>>();
        vec![json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "sessionId": session.id,
                "update": {
                    "sessionUpdate": "available_commands_update",
                    "availableCommands": commands
                }
            }
        })]
    }
}

async fn config_options(config: &Config, session: &AcpSession) -> Vec<Value> {
    let state = session.runtime.state.lock().await;
    let model = config
        .model(&state.model)
        .cloned()
        .or_else(|| config.models.first().cloned());
    let Some(model) = model else {
        return Vec::new();
    };
    let model_options = config
        .models
        .iter()
        .filter(|model| {
            config
                .providers
                .get(&model.provider)
                .map(|provider| provider.enabled)
                .unwrap_or(true)
        })
        .map(|m| {
            let default_thinking = m.effective_default_thinking(&config.default_thinking);
            let efforts = m
                .thinking
                .levels
                .iter()
                .map(|level| {
                    json!({
                        "id": level,
                        "label": thinking_name(level),
                        "default": level == &default_thinking
                    })
                })
                .collect::<Vec<_>>();
            let provider_name = config
                .providers
                .get(&m.provider)
                .and_then(|p| p.name.clone())
                .unwrap_or_else(|| m.provider.clone());
            json!({
                "value": m.id,
                "name": format!("{} · {}", provider_name, m.display_name()),
                "group": provider_name,
                "_meta": {
                    "provider": m.provider,
                    "providerName": provider_name,
                    "reasoningEfforts": efforts
                }
            })
        })
        .collect::<Vec<_>>();
    let groups = config
        .providers
        .iter()
        .filter(|(_, provider)| provider.enabled)
        .map(|(id, provider)| {
            json!({
                "id": id,
                "name": provider.name.clone().unwrap_or_else(|| id.clone())
            })
        })
        .collect::<Vec<_>>();
    let thinking_options = model
        .thinking
        .levels
        .iter()
        .map(|t| json!({"value": t, "name": thinking_name(t)}))
        .collect::<Vec<_>>();
    vec![
        json!({
            "id": "model",
            "name": "Model",
            "category": "model",
            "type": "select",
            "currentValue": model.id,
            "options": model_options,
            "_meta": {"groups": groups}
        }),
        json!({
            "id": "thought_level",
            "name": "Reasoning",
            "category": "thought_level",
            "type": "select",
            "currentValue": state.thinking,
            "options": thinking_options
        }),
    ]
}

fn thinking_name(level: &str) -> &str {
    match level {
        "off" => "Off",
        "minimal" => "Minimal",
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "Extra High",
        "max" => "Max",
        other => other,
    }
}

fn prompt_text(params: &Value) -> Result<String, String> {
    let Some(blocks) = params.get("prompt").and_then(Value::as_array) else {
        return Err("prompt must be an array".into());
    };
    let mut out = String::new();
    for block in blocks {
        match block.get("type").and_then(Value::as_str).unwrap_or("") {
            "text" => {
                if let Some(text) = block.get("text").and_then(Value::as_str) {
                    out.push_str(text);
                }
            }
            "resource_link" => {
                if let Some(uri) = block.get("uri").and_then(Value::as_str) {
                    out.push_str(&format!("\n[resource: {uri}]"));
                }
            }
            other => return Err(format!("unsupported prompt content type '{other}'")),
        }
    }
    Ok(out)
}

fn skill_command_name(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let rest = text.strip_prefix("/skill:")?;
    let name = rest.split_whitespace().next()?;
    Some(name)
}

struct AcpSink {
    tx: mpsc::UnboundedSender<Value>,
    session_id: String,
    compaction_supported: bool,
    compaction_id: Mutex<Option<String>>,
}

impl AcpSink {
    fn send_update(&self, update: Value) {
        let _ = self.tx.send(json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {"sessionId": self.session_id, "update": update}
        }));
    }
}

impl EventSink for AcpSink {
    fn emit(&self, event: AgentEvent) {
        match event {
            AgentEvent::TurnStarted { .. } => {}
            AgentEvent::Text { text, message_id } => self.send_update(json!({
                "sessionUpdate": "agent_message_chunk",
                "messageId": message_id,
                "content": {"type": "text", "text": text}
            })),
            AgentEvent::Thinking { text, message_id } => self.send_update(json!({
                "sessionUpdate": "agent_thought_chunk",
                "messageId": message_id,
                "content": {"type": "text", "text": text}
            })),
            AgentEvent::ToolCall {
                id,
                name,
                title,
                kind,
                input,
                locations,
            } => self.send_update(json!({
                "sessionUpdate": "tool_call",
                "toolCallId": id,
                "title": title,
                "name": name,
                "kind": kind,
                "status": "pending",
                "rawInput": input,
                "locations": locations_json(locations)
            })),
            AgentEvent::ToolUpdate {
                id,
                status,
                content,
                locations,
                diff,
            } => {
                let mut update = json!({
                    "sessionUpdate": "tool_call_update",
                    "toolCallId": id,
                    "status": status.as_str(),
                    "locations": locations_json(locations)
                });
                if let Some(diff) = diff {
                    update["content"] = json!([diff_json(diff)]);
                } else if let Some(content) = content {
                    update["content"] = json!([{
                        "type": "content",
                        "content": {"type": "text", "text": content}
                    }]);
                }
                self.send_update(update);
            }
            AgentEvent::Usage { used, size } => self.send_update(json!({
                "sessionUpdate": "usage_update",
                "used": used,
                "size": size
            })),
            AgentEvent::CompactionStarted { .. } => {
                if self.compaction_supported {
                    let id = format!("cmp_{}", ulid::Ulid::new());
                    if let Ok(mut current) = self.compaction_id.try_lock() {
                        *current = Some(id.clone());
                    }
                    self.send_update(json!({
                        "sessionUpdate": "compaction_update",
                        "compactionId": id,
                        "status": "in_progress"
                    }));
                }
            }
            AgentEvent::CompactionFinished { .. } => {
                if self.compaction_supported {
                    if let Ok(mut current) = self.compaction_id.try_lock() {
                        if let Some(id) = current.take() {
                            self.send_update(json!({
                                "sessionUpdate": "compaction_update",
                                "compactionId": id,
                                "status": "completed"
                            }));
                        }
                    }
                }
            }
            AgentEvent::TurnFinished { .. } | AgentEvent::Error { .. } => {}
            AgentEvent::TokenUsage { .. } => {}
        }
    }
}

fn locations_json(locations: Vec<ToolLocation>) -> Value {
    Value::Array(
        locations
            .into_iter()
            .map(|l| json!({"path": l.path, "line": l.line}))
            .collect(),
    )
}

fn diff_json(diff: EventDiff) -> Value {
    json!({
        "type": "diff",
        "path": diff.path,
        "oldText": diff.old_text,
        "newText": diff.new_text
    })
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": code, "message": message}
    })
}
