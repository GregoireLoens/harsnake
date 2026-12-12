mod common;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use common::*;
use tempfile::TempDir;

fn start_openai_server(body: Arc<Mutex<String>>) -> u16 {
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
                let body_bytes = &buffer[pos + 4..];
                *body.lock().unwrap() = String::from_utf8_lossy(body_bytes).to_string();
            }
            let events = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hello \"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"world\"},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":2,\"total_tokens\":12}}\n\n",
                "data: [DONE]\n\n"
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

fn start_openai_tool_server(bodies: Arc<Mutex<Vec<String>>>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for turn in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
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
                bodies
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buffer[pos + 4..]).to_string());
            }
            let events = if turn == 0 {
                concat!(
                    "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"type\":\"function\",\"function\":{\"name\":\"write_file\",\"arguments\":\"{\\\"path\\\":\\\"oai.txt\\\",\\\"content\\\":\\\"oai\\\"}\"}}]}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
                    "data: [DONE]\n\n"
                )
            } else {
                concat!(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"tool done\"},\"finish_reason\":\"stop\"}]}\n\n",
                    "data: [DONE]\n\n"
                )
            };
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
fn openai_streaming_and_thinking() {
    let tmp = TempDir::new().unwrap();
    let body = Arc::new(Mutex::new(String::new()));
    let port = start_openai_server(body.clone());
    let config = tmp.path().join("harsnake.toml");
    std::fs::write(
        &config,
        format!(
            r#"default_model = "openai-test"
default_thinking = "off"
max_turn_requests = 0

[providers.openai]
kind = "openai"
base_url = "http://127.0.0.1:{port}/v1"
api_key_env = "OPENAI_API_KEY"

[[models]]
id = "openai-test"
provider = "openai"
model = "gpt-test"
context_window = 128000
max_output_tokens = 2048
thinking = ["off","low","medium","high"]
default_thinking = "off"

[compaction]
enabled = true
reserve_tokens = 8192
keep_recent_tokens = 8192
"#
        ),
    )
    .unwrap();
    let scenario = write_scenario(tmp.path(), "{}");
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "--thinking", "high", "hello"])
        .env("OPENAI_API_KEY", "test-key")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("Hello world"));
    let request = body.lock().unwrap().clone();
    assert!(
        request.contains("\"reasoning_effort\":\"high\""),
        "{request}"
    );
    assert!(request.contains("\"model\":\"gpt-test\""), "{request}");
    assert!(request.contains("\"tools\""), "{request}");
}

#[test]
fn openai_streaming_tool_call_loop() {
    let tmp = TempDir::new().unwrap();
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let port = start_openai_tool_server(bodies.clone());
    let config = tmp.path().join("harsnake.toml");
    std::fs::write(
        &config,
        format!(
            r#"default_model = "openai-test"
default_thinking = "off"
max_turn_requests = 0

[providers.openai]
kind = "openai"
base_url = "http://127.0.0.1:{port}/v1"
api_key_env = "OPENAI_API_KEY"

[[models]]
id = "openai-test"
provider = "openai"
model = "gpt-test"
context_window = 128000
max_output_tokens = 2048
thinking = ["off"]
default_thinking = "off"

[compaction]
enabled = true
reserve_tokens = 8192
keep_recent_tokens = 8192
"#
        ),
    )
    .unwrap();
    let scenario = write_scenario(tmp.path(), "{}");
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "write it"])
        .env("OPENAI_API_KEY", "test-key")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("oai.txt")).unwrap(),
        "oai"
    );
    let bodies = bodies.lock().unwrap();
    assert_eq!(bodies.len(), 2);
    assert!(bodies[1].contains("\"role\":\"tool\""), "{}", bodies[1]);
    assert!(
        bodies[1].contains("\"tool_call_id\":\"call_1\""),
        "{}",
        bodies[1]
    );
}
