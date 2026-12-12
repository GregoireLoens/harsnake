use std::collections::{BTreeMap, HashMap, HashSet};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::config::{McpConfig, McpTransport};
use crate::providers::{ToolSpec, take_sse_event};
use crate::tools::ToolOutcome;

const MCP_PROTOCOL_VERSION: &str = "2025-06-18";
const MAX_TOOLS_PER_SERVER: usize = 256;

#[derive(Debug, Clone)]
pub struct SessionMcpServer {
    pub name: String,
    pub transport: McpTransport,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub url: Option<String>,
    pub headers: BTreeMap<String, String>,
}

struct ServerEntry {
    name: String,
    client: Arc<Mutex<Client>>,
    tools: Vec<McpTool>,
}

#[derive(Debug, Clone)]
struct McpTool {
    exposed_name: String,
    remote_name: String,
    description: String,
    input_schema: Value,
}

enum Client {
    Stdio {
        _child: Child,
        stdin: ChildStdin,
        stdout: BufReader<ChildStdout>,
        next_id: u64,
    },
    Http {
        client: reqwest::Client,
        url: String,
        headers: BTreeMap<String, String>,
        session_id: Option<String>,
        next_id: u64,
        timeout: Duration,
    },
}

pub struct McpManager {
    servers: Vec<ServerEntry>,
    by_tool: HashMap<String, (usize, String)>,
}

impl McpManager {
    pub async fn connect(
        config_servers: &BTreeMap<String, McpConfig>,
        session_servers: Vec<SessionMcpServer>,
    ) -> anyhow::Result<Arc<Self>> {
        let mut specs: BTreeMap<String, SessionMcpServer> = BTreeMap::new();
        for (name, cfg) in config_servers {
            if !cfg.enabled {
                continue;
            }
            let mut headers = cfg.headers.clone();
            for (header, env) in &cfg.headers_env {
                if let Ok(value) = std::env::var(env) {
                    if !value.is_empty() {
                        headers.insert(header.clone(), value);
                    }
                }
            }
            specs.insert(
                name.clone(),
                SessionMcpServer {
                    name: name.clone(),
                    transport: cfg.transport,
                    command: cfg.command.clone(),
                    args: cfg.args.clone(),
                    env: cfg.env.clone(),
                    url: cfg.url.clone(),
                    headers,
                },
            );
        }
        for server in session_servers {
            if specs.contains_key(&server.name) {
                anyhow::bail!("duplicate MCP server name '{}'", server.name);
            }
            specs.insert(server.name.clone(), server);
        }

        let mut servers = Vec::new();
        for (_, spec) in specs {
            match connect_one(spec).await {
                Ok(Some(entry)) => servers.push(entry),
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!(server = %e, "MCP server unavailable");
                }
            }
        }
        let mut by_tool = HashMap::new();
        for (idx, server) in servers.iter().enumerate() {
            for tool in &server.tools {
                by_tool.insert(tool.exposed_name.clone(), (idx, tool.remote_name.clone()));
            }
        }
        Ok(Arc::new(Self { servers, by_tool }))
    }

    pub fn tool_specs(&self) -> Vec<ToolSpec> {
        let mut out = Vec::new();
        for server in &self.servers {
            for tool in &server.tools {
                out.push(ToolSpec {
                    name: tool.exposed_name.clone(),
                    description: if tool.description.is_empty() {
                        format!("MCP tool from server '{}'", server.name)
                    } else {
                        tool.description.clone()
                    },
                    input_schema: tool.input_schema.clone(),
                });
            }
        }
        out
    }

    pub async fn call_tool(
        &self,
        exposed: &str,
        arguments: Value,
        cancel: &CancellationToken,
    ) -> ToolOutcome {
        let Some((idx, remote)) = self.by_tool.get(exposed) else {
            return mcp_error(format!("unknown MCP tool '{exposed}'"));
        };
        let server = &self.servers[*idx];
        let mut client = server.client.lock().await;
        match client.call_tool(remote, arguments, cancel).await {
            Ok((text, is_error)) => ToolOutcome {
                content: text,
                is_error,
                locations: Vec::new(),
                diff: None,
            },
            Err(e) => mcp_error(e),
        }
    }
}

fn mcp_error(message: impl Into<String>) -> ToolOutcome {
    ToolOutcome {
        content: message.into(),
        is_error: true,
        locations: Vec::new(),
        diff: None,
    }
}

async fn connect_one(spec: SessionMcpServer) -> anyhow::Result<Option<ServerEntry>> {
    match spec.transport {
        McpTransport::Stdio => connect_stdio(spec).await,
        McpTransport::Http => connect_http(spec).await,
        McpTransport::Sse => anyhow::bail!("SSE MCP transport is not supported"),
    }
}

async fn connect_stdio(spec: SessionMcpServer) -> anyhow::Result<Option<ServerEntry>> {
    let command = spec
        .command
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("stdio MCP server '{}' has no command", spec.name))?;
    let mut cmd = Command::new(command);
    cmd.args(&spec.args)
        .envs(&spec.env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = cmd.spawn()?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| anyhow::anyhow!("cannot open MCP stdin"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow::anyhow!("cannot open MCP stdout"))?;
    let mut client = Client::Stdio {
        _child: child,
        stdin,
        stdout: BufReader::new(stdout),
        next_id: 1,
    };
    let init = tokio::time::timeout(Duration::from_secs(5), client.initialize()).await;
    init.map_err(|_| anyhow::anyhow!("MCP server '{}' initialize timed out", spec.name))??;
    let tools = tokio::time::timeout(Duration::from_secs(5), client.list_tools()).await??;
    let entry = build_entry(spec.name, Arc::new(Mutex::new(client)), tools)?;
    Ok(Some(entry))
}

async fn connect_http(spec: SessionMcpServer) -> anyhow::Result<Option<ServerEntry>> {
    let url = spec
        .url
        .clone()
        .ok_or_else(|| anyhow::anyhow!("HTTP MCP server '{}' has no URL", spec.name))?;
    let client = reqwest::Client::new();
    let mut headers = spec.headers.clone();
    let session_id = None;
    let mut c = Client::Http {
        client,
        url,
        headers: std::mem::take(&mut headers),
        session_id,
        next_id: 1,
        timeout: Duration::from_secs(10),
    };
    tokio::time::timeout(Duration::from_secs(5), c.initialize()).await??;
    let tools = tokio::time::timeout(Duration::from_secs(5), c.list_tools()).await??;
    let entry = build_entry(spec.name, Arc::new(Mutex::new(c)), tools)?;
    Ok(Some(entry))
}

fn build_entry(
    name: String,
    client: Arc<Mutex<Client>>,
    tools: Vec<Value>,
) -> anyhow::Result<ServerEntry> {
    let mut seen = HashSet::new();
    let mut mapped = Vec::new();
    for tool in tools.into_iter().take(MAX_TOOLS_PER_SERVER) {
        let Some(remote) = tool.get("name").and_then(Value::as_str) else {
            continue;
        };
        let exposed = expose_name(&name, remote);
        if !seen.insert(exposed.clone()) {
            continue;
        }
        mapped.push(McpTool {
            exposed_name: exposed,
            remote_name: remote.to_string(),
            description: tool
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            input_schema: tool
                .get("inputSchema")
                .cloned()
                .unwrap_or_else(|| json!({"type": "object", "additionalProperties": true})),
        });
    }
    Ok(ServerEntry {
        name,
        client,
        tools: mapped,
    })
}

fn expose_name(server: &str, tool: &str) -> String {
    let sanitize = |s: &str| {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>()
    };
    let mut name = format!("mcp__{}__{}", sanitize(server), sanitize(tool));
    if name.len() > 64 {
        name.truncate(55);
        name.push_str(&format!("_{:08x}", stable_hash(name.as_bytes())));
    }
    name
}

fn stable_hash(bytes: &[u8]) -> u32 {
    let mut hash = 2_166_136_261u32;
    for b in bytes {
        hash ^= *b as u32;
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

impl Client {
    async fn initialize(&mut self) -> anyhow::Result<Value> {
        let result = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": MCP_PROTOCOL_VERSION,
                    "capabilities": {},
                    "clientInfo": {"name": "harsnake", "version": env!("CARGO_PKG_VERSION")}
                }),
                Duration::from_secs(5),
            )
            .await?;
        self.notify("notifications/initialized", json!({})).await?;
        Ok(result)
    }

    async fn list_tools(&mut self) -> anyhow::Result<Vec<Value>> {
        let mut tools = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..16 {
            let params = cursor
                .take()
                .map(|c| json!({"cursor": c}))
                .unwrap_or_else(|| json!({}));
            let result = self
                .request("tools/list", params, Duration::from_secs(5))
                .await?;
            if let Some(items) = result.get("tools").and_then(Value::as_array) {
                tools.extend(items.iter().cloned());
            }
            cursor = result
                .get("nextCursor")
                .and_then(Value::as_str)
                .map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        Ok(tools)
    }

    async fn call_tool(
        &mut self,
        name: &str,
        arguments: Value,
        cancel: &CancellationToken,
    ) -> Result<(String, bool), String> {
        let result = tokio::select! {
            _ = cancel.cancelled() => return Err("MCP call cancelled".into()),
            result = self.request("tools/call", json!({"name": name, "arguments": arguments}), Duration::from_secs(120)) => result,
        }
        .map_err(|e| e.to_string())?;
        let is_error = result
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        Ok((render_result(&result), is_error))
    }

    async fn request(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> anyhow::Result<Value> {
        match self {
            Client::Stdio {
                stdin,
                stdout,
                next_id,
                ..
            } => {
                let id = *next_id;
                *next_id += 1;
                let request =
                    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
                let mut line = serde_json::to_vec(&request)?;
                line.push(b'\n');
                stdin.write_all(&line).await?;
                stdin.flush().await?;
                let mut buf = String::new();
                let result = tokio::time::timeout(timeout, async {
                    loop {
                        buf.clear();
                        let n = stdout.read_line(&mut buf).await?;
                        if n == 0 {
                            anyhow::bail!("MCP stdio server closed");
                        }
                        let value: Value = match serde_json::from_str(buf.trim()) {
                            Ok(v) => v,
                            Err(_) => continue,
                        };
                        if value.get("id").and_then(Value::as_u64) != Some(id) {
                            continue;
                        }
                        if let Some(error) = value.get("error") {
                            anyhow::bail!("MCP error: {error}");
                        }
                        return Ok(value.get("result").cloned().unwrap_or(Value::Null));
                    }
                })
                .await;
                match result {
                    Ok(v) => v,
                    Err(_) => anyhow::bail!("MCP stdio request timed out"),
                }
            }
            Client::Http {
                client,
                url,
                headers,
                session_id,
                next_id,
                timeout,
            } => {
                let id = *next_id;
                *next_id += 1;
                let body = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
                let mut builder = client
                    .post(url.as_str())
                    .header("content-type", "application/json")
                    .header("accept", "application/json, text/event-stream")
                    .json(&body)
                    .timeout(*timeout);
                for (k, v) in headers.iter() {
                    builder = builder.header(k, v);
                }
                if let Some(session) = session_id {
                    builder = builder.header("mcp-session-id", session.as_str());
                }
                let response = builder.send().await?;
                let status = response.status();
                if !status.is_success() {
                    let text = response.text().await.unwrap_or_default();
                    anyhow::bail!("MCP HTTP {status}: {text}");
                }
                let session = response
                    .headers()
                    .get("mcp-session-id")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string);
                if session.is_some() {
                    *session_id = session;
                }
                let content_type = response
                    .headers()
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                if content_type.contains("text/event-stream") {
                    let text = response.text().await?;
                    let mut buffer = text;
                    while let Some(data) = take_sse_event(&mut buffer) {
                        let value: Value = match serde_json::from_str(&data) {
                            Ok(v) => v,
                            Err(_) => continue,
                        };
                        if value.get("id").and_then(Value::as_u64) != Some(id) {
                            continue;
                        }
                        if let Some(error) = value.get("error") {
                            anyhow::bail!("MCP error: {error}");
                        }
                        return Ok(value.get("result").cloned().unwrap_or(Value::Null));
                    }
                    anyhow::bail!("MCP SSE response without matching id");
                }
                let value: Value = response.json().await?;
                if let Some(error) = value.get("error") {
                    anyhow::bail!("MCP error: {error}");
                }
                Ok(value.get("result").cloned().unwrap_or(Value::Null))
            }
        }
    }

    async fn notify(&mut self, method: &str, params: Value) -> anyhow::Result<()> {
        match self {
            Client::Stdio { stdin, .. } => {
                let mut line = serde_json::to_vec(&json!({
                    "jsonrpc": "2.0", "method": method, "params": params
                }))?;
                line.push(b'\n');
                stdin.write_all(&line).await?;
                stdin.flush().await?;
            }
            Client::Http {
                client,
                url,
                headers,
                session_id,
                timeout,
                ..
            } => {
                let mut builder = client
                    .post(url.as_str())
                    .header("content-type", "application/json")
                    .header("accept", "application/json, text/event-stream")
                    .json(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
                    .timeout(*timeout);
                for (k, v) in headers.iter() {
                    builder = builder.header(k, v);
                }
                if let Some(session) = session_id {
                    builder = builder.header("mcp-session-id", session.as_str());
                }
                let response = builder.send().await?;
                if !response.status().is_success() && response.status().as_u16() != 202 {
                    anyhow::bail!("MCP notification HTTP {}", response.status());
                }
            }
        }
        Ok(())
    }
}

fn render_result(result: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(content) = result.get("content").and_then(Value::as_array) {
        for item in content {
            match item.get("type").and_then(Value::as_str) {
                Some("text") => {
                    if let Some(text) = item.get("text").and_then(Value::as_str) {
                        parts.push(text.to_string());
                    }
                }
                Some(other) => parts.push(format!("[unsupported MCP content: {other}]")),
                None => {}
            }
        }
    }
    if let Some(structured) = result.get("structuredContent") {
        parts.push(serde_json::to_string_pretty(structured).unwrap_or_default());
    }
    if parts.is_empty() {
        serde_json::to_string(result).unwrap_or_default()
    } else {
        parts.join("\n")
    }
}

/// Parse ACP `mcpServers` entries into internal specs.
pub fn parse_acp_servers(value: &Value) -> Result<Vec<SessionMcpServer>, String> {
    let Some(array) = value.as_array() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for item in array {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| "MCP server missing name".to_string())?;
        let kind = item.get("type").and_then(Value::as_str).unwrap_or("stdio");
        let transport = match kind {
            "stdio" => McpTransport::Stdio,
            "http" => McpTransport::Http,
            other => return Err(format!("unsupported MCP transport '{other}'")),
        };
        let mut headers = BTreeMap::new();
        if let Some(arr) = item.get("headers").and_then(Value::as_array) {
            for h in arr {
                if let (Some(n), Some(v)) = (
                    h.get("name").and_then(Value::as_str),
                    h.get("value").and_then(Value::as_str),
                ) {
                    headers.insert(n.to_string(), v.to_string());
                }
            }
        }
        let mut env = BTreeMap::new();
        if let Some(arr) = item.get("env").and_then(Value::as_array) {
            for e in arr {
                if let (Some(n), Some(v)) = (
                    e.get("name").and_then(Value::as_str),
                    e.get("value").and_then(Value::as_str),
                ) {
                    env.insert(n.to_string(), v.to_string());
                }
            }
        }
        out.push(SessionMcpServer {
            name: name.to_string(),
            transport,
            command: item
                .get("command")
                .and_then(Value::as_str)
                .map(str::to_string),
            args: item
                .get("args")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            env,
            url: item.get("url").and_then(Value::as_str).map(str::to_string),
            headers,
        });
    }
    Ok(out)
}
