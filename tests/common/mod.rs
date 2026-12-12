#![allow(dead_code)]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::Value;

pub fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_harsnake")
}

pub fn write_config(dir: &Path, context_window: u64, reserve: u64, keep: u64) -> PathBuf {
    let path = dir.join("harsnake.toml");
    std::fs::write(
        &path,
        format!(
            r#"default_model = "mock"
default_thinking = "off"
max_turn_requests = 0

[providers.mock]
kind = "mock"
base_url = "mock://local"

[[models]]
id = "mock"
provider = "mock"
model = "mock"
context_window = {context_window}
max_output_tokens = 2048
thinking = ["off","low","medium","high"]
default_thinking = "off"

[compaction]
enabled = true
reserve_tokens = {reserve}
keep_recent_tokens = {keep}
max_per_turn = 8
"#
        ),
    )
    .unwrap();
    path
}

pub fn write_scenario(dir: &Path, json: &str) -> PathBuf {
    let path = dir.join("scenario.json");
    std::fs::write(&path, json).unwrap();
    path
}

pub fn write_skill(dir: &Path, name: &str, description: &str, body: &str) -> PathBuf {
    let skill_dir = dir.join(".agents").join("skills").join(name);
    std::fs::create_dir_all(skill_dir.join("references")).unwrap();
    std::fs::write(
        skill_dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: {description}\n---\n{body}\n"),
    )
    .unwrap();
    std::fs::write(
        skill_dir.join("references").join("info.txt"),
        "reference!\n",
    )
    .unwrap();
    skill_dir
}

pub fn cli_command(dir: &Path, config: &Path, scenario: &Path) -> Command {
    let mut cmd = Command::new(bin());
    cmd.current_dir(dir)
        .env("HARSNAKE_CONFIG", config)
        .env("HOME", dir)
        .env("HARSNAKE_MOCK_SCENARIO", scenario)
        .env("HARSNAKE_LOG", "error");
    cmd
}

pub struct AcpClient {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl AcpClient {
    pub fn spawn(dir: &Path, config: &Path, scenario: &Path) -> Self {
        let mut child = Command::new(bin())
            .arg("acp")
            .current_dir(dir)
            .env("HARSNAKE_CONFIG", config)
            .env("HOME", dir)
            .env("HARSNAKE_MOCK_SCENARIO", scenario)
            .env("HARSNAKE_LOG", "error")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn harsnake acp");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
        }
    }

    pub fn send(&mut self, value: Value) {
        writeln!(self.stdin, "{value}").unwrap();
        self.stdin.flush().unwrap();
    }

    pub fn recv(&mut self) -> Value {
        let mut line = String::new();
        let n = self.stdout.read_line(&mut line).expect("read acp line");
        assert!(n > 0, "ACP server closed stdout");
        serde_json::from_str(line.trim()).expect("valid JSON-RPC")
    }

    pub fn initialize(&mut self, compaction: bool) -> Value {
        let caps = if compaction {
            serde_json::json!({"session": {"compaction": {}}})
        } else {
            serde_json::json!({})
        };
        self.send(serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": 1, "clientCapabilities": caps, "clientInfo": {"name": "test", "version": "0"}}
        }));
        self.recv()
    }

    pub fn new_session(&mut self, id: u64, cwd: &Path) -> Value {
        self.send(serde_json::json!({
            "jsonrpc": "2.0", "id": id, "method": "session/new",
            "params": {"cwd": cwd.to_string_lossy(), "mcpServers": []}
        }));
        self.recv()
    }

    pub fn prompt(&mut self, id: u64, session: &str, text: &str) {
        self.send(serde_json::json!({
            "jsonrpc": "2.0", "id": id, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": [{"type": "text", "text": text}]}
        }));
    }

    pub fn wait_response(&mut self, id: u64) -> (Value, Vec<Value>) {
        let mut updates = Vec::new();
        loop {
            let msg = self.recv();
            if msg.get("id").and_then(Value::as_u64) == Some(id) {
                return (msg, updates);
            }
            if msg.get("method").and_then(Value::as_str) == Some("session/update") {
                updates.push(msg);
            }
        }
    }

    pub fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
