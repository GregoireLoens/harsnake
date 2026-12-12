use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use globset::Glob;
use ignore::WalkBuilder;
use regex::Regex;
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::events::ToolLocation;
use crate::mcp::McpManager;
use crate::messages::ToolCall;
use crate::providers::ToolSpec;

#[derive(Debug, Clone, Default)]
pub struct ToolOutcome {
    pub content: String,
    pub is_error: bool,
    pub locations: Vec<ToolLocation>,
    pub diff: Option<Diff>,
}

#[derive(Debug, Clone)]
pub struct Diff {
    pub path: String,
    pub old_text: Option<String>,
    pub new_text: String,
}

pub struct ToolRegistry {
    cwd: PathBuf,
    skill_roots: Vec<PathBuf>,
    allow_skill_write: bool,
    mcp: Option<Arc<McpManager>>,
    bash_timeout: Duration,
    allowed: Option<Vec<String>>,
    denied: HashSet<String>,
}

impl ToolRegistry {
    pub fn new(cwd: PathBuf) -> Self {
        Self {
            cwd,
            skill_roots: Vec::new(),
            allow_skill_write: false,
            mcp: None,
            bash_timeout: Duration::from_secs(120),
            allowed: None,
            denied: HashSet::new(),
        }
    }

    pub fn with_skill_roots(mut self, roots: Vec<PathBuf>, allow_write: bool) -> Self {
        self.skill_roots = roots;
        self.allow_skill_write = allow_write;
        self
    }

    pub fn with_mcp(mut self, mcp: Arc<McpManager>) -> Self {
        self.mcp = Some(mcp);
        self
    }

    pub fn with_allowed_tools(mut self, tools: Option<Vec<String>>) -> Self {
        self.allowed = tools;
        self
    }

    pub fn with_denied_tools(mut self, tools: impl IntoIterator<Item = String>) -> Self {
        self.denied = tools.into_iter().collect();
        self
    }

    pub fn rebase(&self, cwd: PathBuf) -> Self {
        Self {
            cwd,
            skill_roots: self.skill_roots.clone(),
            allow_skill_write: self.allow_skill_write,
            mcp: self.mcp.clone(),
            bash_timeout: self.bash_timeout,
            allowed: self.allowed.clone(),
            denied: self.denied.clone(),
        }
    }

    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    pub fn allows_tool(&self, name: &str) -> bool {
        if self.denied.contains(name) {
            return false;
        }
        let Some(allowed) = &self.allowed else {
            return true;
        };
        allowed.iter().any(|tool| {
            tool == name
                || tool == "mcp__*" && name.starts_with("mcp__")
                || tool.ends_with('*') && name.starts_with(tool.trim_end_matches('*'))
        })
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        let mut specs = vec![
            read_spec(),
            write_spec(),
            edit_spec(),
            bash_spec(),
            glob_spec(),
            grep_spec(),
        ]
        .into_iter()
        .filter(|spec| self.allows_tool(&spec.name))
        .collect::<Vec<_>>();
        if let Some(mcp) = &self.mcp {
            specs.extend(
                mcp.tool_specs()
                    .into_iter()
                    .filter(|spec| self.allows_tool(&spec.name)),
            );
        }
        specs
    }

    pub async fn execute(&self, call: &ToolCall, cancel: &CancellationToken) -> ToolOutcome {
        if !self.allows_tool(&call.name) {
            return err(format!(
                "tool '{}' is not available to this agent profile",
                call.name
            ));
        }
        if call.name.starts_with("mcp__") {
            let Some(mcp) = &self.mcp else {
                return err(format!("MCP tool '{}' is not available", call.name));
            };
            return mcp
                .call_tool(&call.name, call.arguments.clone(), cancel)
                .await;
        }
        match call.name.as_str() {
            "read_file" => self.read_file(&call.arguments),
            "write_file" => self.write_file(&call.arguments),
            "edit_file" => self.edit_file(&call.arguments),
            "bash" => self.bash(&call.arguments, cancel).await,
            "glob" => self.glob(&call.arguments),
            "grep" => self.grep(&call.arguments),
            other => err(format!("unknown tool '{other}'")),
        }
    }

    fn resolve(&self, raw: &str, write: bool) -> Result<PathBuf, String> {
        if raw.trim().is_empty() {
            return Err("path must not be empty".into());
        }
        let candidate = if Path::new(raw).is_absolute() {
            PathBuf::from(raw)
        } else {
            self.cwd.join(raw)
        };
        let candidate = normalize_path(&candidate);
        let cwd = self
            .cwd
            .canonicalize()
            .map_err(|e| format!("cannot resolve workspace: {e}"))?;
        let check = if candidate.exists() {
            candidate
                .canonicalize()
                .map_err(|e| format!("cannot resolve {}: {e}", candidate.display()))?
        } else {
            let parent = candidate.parent().unwrap_or(&cwd);
            let parent = parent
                .canonicalize()
                .map_err(|e| format!("cannot resolve {}: {e}", parent.display()))?;
            parent.join(candidate.file_name().unwrap_or_default())
        };
        let in_cwd = check.starts_with(&cwd);
        let in_skill = self.skill_roots.iter().any(|root| {
            root.canonicalize()
                .map(|r| check.starts_with(r))
                .unwrap_or(false)
        });
        if !in_cwd && !in_skill {
            return Err(format!(
                "path '{}' escapes the workspace and skill roots",
                raw
            ));
        }
        if write && !in_cwd && !(in_skill && self.allow_skill_write) {
            return Err(format!("write to '{}' is outside the workspace", raw));
        }
        Ok(check)
    }

    fn read_file(&self, args: &Value) -> ToolOutcome {
        let path = args.get("path").and_then(Value::as_str).unwrap_or("");
        let path = match self.resolve(path, false) {
            Ok(p) => p,
            Err(e) => return err(e),
        };
        let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(2000)
            .min(10_000) as usize;
        match std::fs::read(&path) {
            Ok(bytes) => {
                if bytes.iter().take(8192).any(|b| *b == 0) {
                    return err(format!("{} appears to be binary", path.display()));
                }
                let text = String::from_utf8_lossy(&bytes);
                let lines = text.lines().skip(offset).take(limit);
                let mut out = String::new();
                let mut count = 0;
                for (idx, line) in lines.enumerate() {
                    out.push_str(&format!("{}: {}\n", offset + idx + 1, line));
                    count += 1;
                }
                if out.len() > 256 * 1024 {
                    out.truncate(256 * 1024);
                    out.push_str("\n... [truncated at 256 KiB]\n");
                }
                if count == 0 {
                    out.push_str(&format!("[no lines at offset {offset}]\n"));
                }
                ok(out, path)
            }
            Err(e) => err(format!("cannot read {}: {e}", path.display())),
        }
    }

    fn write_file(&self, args: &Value) -> ToolOutcome {
        let path = args.get("path").and_then(Value::as_str).unwrap_or("");
        let path = match self.resolve(path, true) {
            Ok(p) => p,
            Err(e) => return err(e),
        };
        let content = args.get("content").and_then(Value::as_str).unwrap_or("");
        let old = std::fs::read_to_string(&path).ok();
        if let Some(parent) = path.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                return err(format!("cannot create {}: {e}", parent.display()));
            }
        }
        let tmp = path.with_extension(format!("harsnake-tmp-{}", std::process::id()));
        if let Err(e) = std::fs::write(&tmp, content) {
            return err(format!("cannot write {}: {e}", tmp.display()));
        }
        if let Err(e) = std::fs::rename(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp);
            return err(format!("cannot replace {}: {e}", path.display()));
        }
        let mut out = ok(
            format!("Wrote {} bytes to {}\n", content.len(), path.display()),
            path.clone(),
        );
        out.diff = Some(Diff {
            path: path.display().to_string(),
            old_text: old,
            new_text: content.to_string(),
        });
        out
    }

    fn edit_file(&self, args: &Value) -> ToolOutcome {
        let path = args.get("path").and_then(Value::as_str).unwrap_or("");
        let path = match self.resolve(path, true) {
            Ok(p) => p,
            Err(e) => return err(e),
        };
        let old_string = args.get("old_string").and_then(Value::as_str).unwrap_or("");
        let new_string = args.get("new_string").and_then(Value::as_str).unwrap_or("");
        let replace_all = args
            .get("replace_all")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if old_string.is_empty() {
            return err("old_string must not be empty");
        }
        let old = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => return err(format!("cannot read {}: {e}", path.display())),
        };
        let count = old.matches(old_string).count();
        if count == 0 {
            return err(format!("old_string not found in {}", path.display()));
        }
        if count > 1 && !replace_all {
            return err(format!(
                "old_string is not unique in {} ({} matches); set replace_all or provide more context",
                path.display(),
                count
            ));
        }
        let new = if replace_all {
            old.replace(old_string, new_string)
        } else {
            old.replacen(old_string, new_string, 1)
        };
        if let Err(e) = std::fs::write(&path, &new) {
            return err(format!("cannot write {}: {e}", path.display()));
        }
        let mut out = ok(
            format!(
                "Edited {} ({} replacement{})\n",
                path.display(),
                if replace_all { count } else { 1 },
                if replace_all && count > 1 { "s" } else { "" }
            ),
            path.clone(),
        );
        out.diff = Some(Diff {
            path: path.display().to_string(),
            old_text: Some(old),
            new_text: new,
        });
        out
    }

    async fn bash(&self, args: &Value, cancel: &CancellationToken) -> ToolOutcome {
        let command = args.get("command").and_then(Value::as_str).unwrap_or("");
        if command.trim().is_empty() {
            return err("command must not be empty");
        }
        let timeout = args
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .map(Duration::from_millis)
            .unwrap_or(self.bash_timeout)
            .min(Duration::from_secs(600));
        let mut cmd = Command::new("/bin/bash");
        cmd.arg("-lc")
            .arg(command)
            .current_dir(&self.cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(unix)]
        {
            cmd.process_group(0);
        }
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(e) => return err(format!("cannot spawn bash: {e}")),
        };
        let pid = child.id();
        let mut stdout = child.stdout.take();
        let mut stderr = child.stderr.take();
        let out_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            if let Some(s) = &mut stdout {
                let _ = s.read_to_end(&mut buf).await;
            }
            buf
        });
        let err_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            if let Some(s) = &mut stderr {
                let _ = s.read_to_end(&mut buf).await;
            }
            buf
        });
        let result = tokio::select! {
            _ = cancel.cancelled() => {
                kill_group(pid);
                let _ = child.kill().await;
                return err("command cancelled");
            }
            _ = tokio::time::sleep(timeout) => {
                kill_group(pid);
                let _ = child.kill().await;
                return err(format!("command timed out after {} ms", timeout.as_millis()));
            }
            status = child.wait() => status,
        };
        let stdout = out_task.await.unwrap_or_default();
        let stderr = err_task.await.unwrap_or_default();
        let code = result.map(|s| s.code()).ok().flatten();
        let mut out = String::new();
        out.push_str(&format!("exit_code: {}\n", code.unwrap_or(-1)));
        if !stdout.is_empty() {
            out.push_str("stdout:\n");
            out.push_str(&truncate_output(&String::from_utf8_lossy(&stdout)));
        }
        if !stderr.is_empty() {
            out.push_str("stderr:\n");
            out.push_str(&truncate_output(&String::from_utf8_lossy(&stderr)));
        }
        let mut outcome = if code == Some(0) {
            ok(out, self.cwd.clone())
        } else {
            let mut o = err(out);
            o.locations = vec![ToolLocation {
                path: self.cwd.display().to_string(),
                line: None,
            }];
            o
        };
        outcome.locations = vec![ToolLocation {
            path: self.cwd.display().to_string(),
            line: None,
        }];
        outcome
    }

    fn glob(&self, args: &Value) -> ToolOutcome {
        let pattern = args.get("pattern").and_then(Value::as_str).unwrap_or("*");
        let base = args.get("path").and_then(Value::as_str).unwrap_or(".");
        let base = match self.resolve(base, false) {
            Ok(p) => p,
            Err(e) => return err(e),
        };
        let glob = match Glob::new(pattern) {
            Ok(g) => g.compile_matcher(),
            Err(e) => return err(format!("invalid glob: {e}")),
        };
        let mut results = Vec::new();
        for entry in WalkBuilder::new(&base)
            .hidden(false)
            .git_ignore(true)
            .filter_entry(|e| e.file_name() != "target" && e.file_name() != "node_modules")
            .build()
            .flatten()
        {
            if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(&self.cwd)
                .unwrap_or(entry.path())
                .to_string_lossy();
            if glob.is_match(rel.as_ref()) {
                results.push(rel.to_string());
                if results.len() >= 1000 {
                    break;
                }
            }
        }
        results.sort();
        let mut text = results.join("\n");
        if results.len() >= 1000 {
            text.push_str("\n... [truncated at 1000 entries]");
        }
        if text.is_empty() {
            text = "[no matches]".into();
        }
        ok(text, base)
    }

    fn grep(&self, args: &Value) -> ToolOutcome {
        let pattern = args.get("pattern").and_then(Value::as_str).unwrap_or("");
        let base = args.get("path").and_then(Value::as_str).unwrap_or(".");
        let base = match self.resolve(base, false) {
            Ok(p) => p,
            Err(e) => return err(e),
        };
        let glob = args
            .get("glob")
            .and_then(Value::as_str)
            .and_then(|g| Glob::new(g).ok())
            .map(|g| g.compile_matcher());
        let re = match Regex::new(pattern) {
            Ok(re) => re,
            Err(e) => return err(format!("invalid regex: {e}")),
        };
        let context = args
            .get("context_lines")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let mut results = Vec::new();
        for entry in WalkBuilder::new(&base)
            .hidden(false)
            .git_ignore(true)
            .filter_entry(|e| e.file_name() != "target" && e.file_name() != "node_modules")
            .build()
            .flatten()
        {
            if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                continue;
            }
            let rel = entry.path().strip_prefix(&self.cwd).unwrap_or(entry.path());
            if let Some(glob) = &glob {
                if !glob.is_match(rel) {
                    continue;
                }
            }
            let Ok(bytes) = std::fs::read(entry.path()) else {
                continue;
            };
            if bytes.len() > 512 * 1024 || bytes.iter().take(4096).any(|b| *b == 0) {
                continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<&str> = text.lines().collect();
            for (idx, line) in lines.iter().enumerate() {
                if re.is_match(line) {
                    let start = idx.saturating_sub(context);
                    let end = (idx + context + 1).min(lines.len());
                    for i in start..end {
                        results.push(format!("{}:{}: {}", rel.display(), i + 1, lines[i]));
                    }
                    if results.len() >= 100 {
                        break;
                    }
                }
            }
            if results.len() >= 100 {
                break;
            }
        }
        let mut text = results.join("\n");
        if results.len() >= 100 {
            text.push_str("\n... [truncated at 100 matches]");
        }
        if text.is_empty() {
            text = "[no matches]".into();
        }
        ok(text, base)
    }
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn truncate_output(s: &str) -> String {
    const HEAD: usize = 32 * 1024;
    const TAIL: usize = 32 * 1024;
    if s.len() <= HEAD + TAIL {
        return s.to_string();
    }
    format!(
        "{}\n... [truncated {} bytes] ...\n{}",
        &s[..HEAD],
        s.len() - HEAD - TAIL,
        &s[s.len() - TAIL..]
    )
}

#[cfg(unix)]
fn kill_group(pid: Option<u32>) {
    if let Some(pid) = pid {
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
}

fn ok(content: String, path: PathBuf) -> ToolOutcome {
    ToolOutcome {
        content,
        is_error: false,
        locations: vec![ToolLocation {
            path: path.display().to_string(),
            line: None,
        }],
        diff: None,
    }
}

fn err(content: impl Into<String>) -> ToolOutcome {
    ToolOutcome {
        content: content.into(),
        is_error: true,
        locations: Vec::new(),
        diff: None,
    }
}

fn read_spec() -> ToolSpec {
    ToolSpec {
        name: "read_file".into(),
        description: "Read a UTF-8 text file with line numbers. Paths are relative to the workspace. Use offset/limit for large files.".into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "offset": {"type": "integer", "minimum": 0},
                "limit": {"type": "integer", "minimum": 1}
            },
            "required": ["path"]
        }),
    }
}

fn write_spec() -> ToolSpec {
    ToolSpec {
        name: "write_file".into(),
        description:
            "Create or replace a file with the given content. Parent directories are created."
                .into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "content": {"type": "string"}
            },
            "required": ["path", "content"]
        }),
    }
}

fn edit_spec() -> ToolSpec {
    ToolSpec {
        name: "edit_file".into(),
        description: "Replace an exact string in a file. By default old_string must be unique; set replace_all to replace every occurrence.".into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "old_string": {"type": "string"},
                "new_string": {"type": "string"},
                "replace_all": {"type": "boolean"}
            },
            "required": ["path", "old_string", "new_string"]
        }),
    }
}

fn bash_spec() -> ToolSpec {
    ToolSpec {
        name: "bash".into(),
        description: "Run a shell command in the workspace with /bin/bash -lc. Returns exit code, stdout and stderr. Use timeout_ms to bound execution.".into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "command": {"type": "string"},
                "timeout_ms": {"type": "integer", "minimum": 1}
            },
            "required": ["command"]
        }),
    }
}

fn glob_spec() -> ToolSpec {
    ToolSpec {
        name: "glob".into(),
        description: "Find files by glob pattern relative to the workspace or a subdirectory."
            .into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "pattern": {"type": "string"},
                "path": {"type": "string"}
            },
            "required": ["pattern"]
        }),
    }
}

fn grep_spec() -> ToolSpec {
    ToolSpec {
        name: "grep".into(),
        description: "Search file contents with a regular expression. Returns path:line:text."
            .into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "pattern": {"type": "string"},
                "path": {"type": "string"},
                "glob": {"type": "string"},
                "context_lines": {"type": "integer", "minimum": 0}
            },
            "required": ["pattern"]
        }),
    }
}
