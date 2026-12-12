mod common;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use common::*;
use tempfile::TempDir;

fn start_anthropic_server(body: Arc<Mutex<String>>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 4096];
            let mut headers_end = None;
            let mut content_length = 0usize;
            while headers_end.is_none() || buffer.len() < headers_end.unwrap() + 4 + content_length
            {
                let n = match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(_) => break,
                };
                buffer.extend_from_slice(&chunk[..n]);
                if headers_end.is_none() {
                    headers_end = buffer.windows(4).position(|w| w == b"\r\n\r\n");
                    if let Some(pos) = headers_end {
                        let headers = String::from_utf8_lossy(&buffer[..pos]).to_lowercase();
                        content_length = headers
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                    }
                }
            }
            if let Some(pos) = headers_end {
                *body.lock().unwrap() = String::from_utf8_lossy(&buffer[pos + 4..]).to_string();
            }
            let events = concat!(
                "event: message_start\n",
                "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":12}}}\n\n",
                "event: content_block_start\n",
                "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\"}}\n\n",
                "event: content_block_delta\n",
                "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello Anthropic\"}}\n\n",
                "event: message_delta\n",
                "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":3}}\n\n",
                "event: message_stop\n",
                "data: {\"type\":\"message_stop\"}\n\n"
            );
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                events.len(),
                events
            );
        }
    });
    port
}

#[test]
fn anthropic_streaming_and_thinking_budget() {
    let tmp = TempDir::new().unwrap();
    let body = Arc::new(Mutex::new(String::new()));
    let port = start_anthropic_server(body.clone());
    let config = tmp.path().join("harsnake.toml");
    std::fs::write(
        &config,
        format!(
            r#"default_model = "claude-test"
default_thinking = "off"
max_turn_requests = 0

[providers.anthropic]
kind = "anthropic"
base_url = "http://127.0.0.1:{port}"
api_key_env = "ANTHROPIC_API_KEY"

[[models]]
id = "claude-test"
provider = "anthropic"
model = "claude-test"
context_window = 200000
max_output_tokens = 8192
thinking = ["off","low","medium","high"]
default_thinking = "off"
thinking_budgets = {{ high = 4096 }}

[compaction]
enabled = true
reserve_tokens = 16384
keep_recent_tokens = 20000
"#
        ),
    )
    .unwrap();
    let scenario = write_scenario(tmp.path(), "{}");
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "--thinking", "high", "hello"])
        .env("ANTHROPIC_API_KEY", "test-key")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("Hello Anthropic"));
    let request = body.lock().unwrap().clone();
    assert!(request.contains("\"budget_tokens\":4096"), "{request}");
    assert!(request.contains("\"type\":\"enabled\""), "{request}");
}
