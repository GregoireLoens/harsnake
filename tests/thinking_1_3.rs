use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use tempfile::TempDir;

fn serve(responses: Vec<String>) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let captured = bodies.clone();
    thread::spawn(move || {
        for response in responses {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 8192];
            let mut headers_end = None;
            let mut content_length = 0usize;
            while headers_end.is_none() || buffer.len() < headers_end.unwrap() + 4 + content_length
            {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buffer.extend_from_slice(&chunk[..n]);
                if headers_end.is_none() {
                    headers_end = buffer.windows(4).position(|w| w == b"\r\n\r\n");
                    if let Some(pos) = headers_end {
                        let headers = String::from_utf8_lossy(&buffer[..pos]).to_lowercase();
                        content_length = headers
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length:"))
                            .and_then(|value| value.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                    }
                }
            }
            if let Some(pos) = headers_end {
                captured
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buffer[pos + 4..]).to_string());
            }
            let _ = stream.write_all(response.as_bytes());
        }
    });
    (port, bodies)
}

fn sse(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    )
}

fn run_config(dir: &TempDir, config: &str, scenario: &str) -> std::path::PathBuf {
    let path = dir.path().join("harsnake.toml");
    std::fs::write(&path, config).unwrap();
    std::fs::write(dir.path().join("scenario.json"), scenario).unwrap();
    path
}

#[test]
fn openai_maps_xhigh_to_provider_value() {
    let tmp = TempDir::new().unwrap();
    let (port, bodies) = serve(vec![sse(concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"mapped\"},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1,\"total_tokens\":2}}\n\n",
        "data: [DONE]\n\n"
    ))]);
    let config = run_config(
        &tmp,
        &format!(
            r#"default_model = "demo/model"
default_thinking = "off"

[providers.demo]
api = "openai-completions"
base_url = "http://127.0.0.1:{port}/v1"
auth = "none"

[[models]]
id = "demo/model"
provider = "demo"
model = "model"
context_window = 128000
max_output_tokens = 4096
thinking = {{ levels = ["off", "high", "xhigh"], default = "high", format = "openai-effort", provider_values = {{ xhigh = "high" }} }}
"#
        ),
        "{}",
    );
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_harsnake"))
        .current_dir(tmp.path())
        .env("HARSNAKE_CONFIG", &config)
        .env("HARSNAKE_MOCK_SCENARIO", tmp.path().join("scenario.json"))
        .env("HARSNAKE_AUTH_FILE", tmp.path().join("auth.json"))
        .args(["run", "--thinking", "xhigh", "hi"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("mapped"));
    let body = bodies.lock().unwrap()[0].clone();
    assert!(body.contains("\"reasoning_effort\":\"high\""), "{body}");
}

#[test]
fn openrouter_uses_reasoning_object() {
    let tmp = TempDir::new().unwrap();
    let (port, bodies) = serve(vec![sse(concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"router\"},\"finish_reason\":\"stop\"}]}\n\n",
        "data: [DONE]\n\n"
    ))]);
    let config = run_config(
        &tmp,
        &format!(
            r#"default_model = "openrouter/model"
default_thinking = "off"

[providers.openrouter]
api = "openai-completions"
base_url = "http://127.0.0.1:{port}/v1"
auth = "none"

[[models]]
id = "openrouter/model"
provider = "openrouter"
model = "model"
context_window = 128000
max_output_tokens = 4096
thinking = ["off", "low", "high"]
"#
        ),
        "{}",
    );
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_harsnake"))
        .current_dir(tmp.path())
        .env("HARSNAKE_CONFIG", &config)
        .env("HARSNAKE_AUTH_FILE", tmp.path().join("auth.json"))
        .args(["run", "--thinking", "high", "hi"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let body = bodies.lock().unwrap()[0].clone();
    assert!(
        body.contains("\"reasoning\":{\"effort\":\"high\"}"),
        "{body}"
    );
    assert!(!body.contains("\"reasoning_effort\""), "{body}");
}

#[test]
fn always_thinking_rejects_off() {
    let tmp = TempDir::new().unwrap();
    let config = run_config(
        &tmp,
        r#"default_model = "demo/model"
default_thinking = "low"

[providers.demo]
api = "openai-completions"
base_url = "http://127.0.0.1:1/v1"
auth = "none"

[[models]]
id = "demo/model"
provider = "demo"
model = "model"
context_window = 128000
max_output_tokens = 4096
thinking = ["minimal", "low", "high"]
"#,
        "{}",
    );
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_harsnake"))
        .current_dir(tmp.path())
        .env("HARSNAKE_CONFIG", &config)
        .env("HARSNAKE_AUTH_FILE", tmp.path().join("auth.json"))
        .args(["run", "--thinking", "off", "hi"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("does not support thinking 'off'"),
        "{stderr}"
    );
    assert!(stderr.contains("minimal, low, high"), "{stderr}");
}

#[test]
fn anthropic_adaptive_and_signature_replay() {
    let tmp = TempDir::new().unwrap();
    let first = concat!(
        "event: message_start\n",
        "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":10}}}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"plan\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"signature_delta\",\"signature\":\"sig-1\"}}\n\n",
        "event: content_block_stop\n",
        "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"tool_use\",\"id\":\"call_1\",\"name\":\"bash\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"command\\\":\\\"echo hi\\\"}\"}}\n\n",
        "event: content_block_stop\n",
        "data: {\"type\":\"content_block_stop\",\"index\":1}\n\n",
        "event: message_delta\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":5}}\n\n",
        "event: message_stop\n",
        "data: {\"type\":\"message_stop\"}\n\n"
    );
    let second = concat!(
        "event: message_start\n",
        "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":20}}}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"anthropic done\"}}\n\n",
        "event: message_delta\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":3}}\n\n",
        "event: message_stop\n",
        "data: {\"type\":\"message_stop\"}\n\n"
    );
    let (port, bodies) = serve(vec![sse(first), sse(second)]);
    let config = run_config(
        &tmp,
        &format!(
            r#"default_model = "anthropic/model"
default_thinking = "off"

[providers.anthropic]
api = "anthropic-messages"
base_url = "http://127.0.0.1:{port}"
auth = "none"

[[models]]
id = "anthropic/model"
provider = "anthropic"
model = "model"
context_window = 200000
max_output_tokens = 8192
thinking = {{ levels = ["off", "high"], default = "high", format = "anthropic-adaptive", provider_values = {{ high = "high" }} }}
"#
        ),
        "{}",
    );
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_harsnake"))
        .current_dir(tmp.path())
        .env("HARSNAKE_CONFIG", &config)
        .env("HARSNAKE_AUTH_FILE", tmp.path().join("auth.json"))
        .args(["run", "--thinking", "high", "use a tool"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("anthropic done"));
    let bodies = bodies.lock().unwrap();
    assert_eq!(bodies.len(), 2);
    assert!(bodies[0].contains("\"type\":\"adaptive\""), "{}", bodies[0]);
    assert!(bodies[0].contains("\"effort\":\"high\""), "{}", bodies[0]);
    assert!(
        bodies[1].contains("\"signature\":\"sig-1\""),
        "{}",
        bodies[1]
    );
    assert!(bodies[1].contains("\"thinking\":\"plan\""), "{}", bodies[1]);
}

#[test]
fn openai_responses_preserves_reasoning_items() {
    let tmp = TempDir::new().unwrap();
    let first = concat!(
        "data: {\"type\":\"response.output_item.done\",\"output_index\":0,\"item\":{\"id\":\"rs_1\",\"type\":\"reasoning\",\"encrypted_content\":\"enc-1\",\"summary\":[]}}\n\n",
        "data: {\"type\":\"response.output_item.done\",\"output_index\":1,\"item\":{\"type\":\"function_call\",\"call_id\":\"call_1\",\"name\":\"bash\",\"arguments\":\"{\\\"command\\\":\\\"echo hi\\\"}\"}}\n\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\",\"usage\":{\"input_tokens\":10,\"output_tokens\":5,\"total_tokens\":15},\"output\":[{\"id\":\"rs_1\",\"type\":\"reasoning\",\"encrypted_content\":\"enc-1\",\"summary\":[]}]}}\n\n"
    );
    let second = concat!(
        "data: {\"type\":\"response.output_text.delta\",\"delta\":\"responses done\"}\n\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\",\"usage\":{\"input_tokens\":20,\"output_tokens\":3,\"total_tokens\":23}}}\n\n"
    );
    let (port, bodies) = serve(vec![sse(first), sse(second)]);
    let config = run_config(
        &tmp,
        &format!(
            r#"default_model = "openai/model"
default_thinking = "medium"

[providers.openai]
api = "openai-responses"
base_url = "http://127.0.0.1:{port}/v1"
auth = "none"

[[models]]
id = "openai/model"
provider = "openai"
model = "model"
context_window = 128000
max_output_tokens = 4096
thinking = ["off", "minimal", "low", "medium", "high"]
default_thinking = "medium"
"#
        ),
        "{}",
    );
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_harsnake"))
        .current_dir(tmp.path())
        .env("HARSNAKE_CONFIG", &config)
        .env("HARSNAKE_AUTH_FILE", tmp.path().join("auth.json"))
        .args(["run", "hi"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("responses done"));
    let bodies = bodies.lock().unwrap();
    assert_eq!(bodies.len(), 2);
    assert!(
        bodies[1].contains("\"encrypted_content\":\"enc-1\""),
        "{}",
        bodies[1]
    );
    assert!(
        bodies[1].contains("\"type\":\"function_call_output\""),
        "{}",
        bodies[1]
    );
}

#[test]
fn google_maps_thinking_level_and_streams() {
    let tmp = TempDir::new().unwrap();
    let body = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"google done\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":5,\"candidatesTokenCount\":2,\"totalTokenCount\":7}}\n\n";
    let (port, bodies) = serve(vec![sse(body)]);
    let config = run_config(
        &tmp,
        &format!(
            r#"default_model = "google/model"
default_thinking = "off"

[providers.google]
api = "google-generative-ai"
base_url = "http://127.0.0.1:{port}"
auth = "none"

[[models]]
id = "google/model"
provider = "google"
model = "gemini-test"
context_window = 128000
max_output_tokens = 4096
thinking = {{ levels = ["off", "high"], default = "high", format = "google-level", provider_values = {{ high = "high" }} }}
"#
        ),
        "{}",
    );
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_harsnake"))
        .current_dir(tmp.path())
        .env("HARSNAKE_CONFIG", &config)
        .env("HARSNAKE_AUTH_FILE", tmp.path().join("auth.json"))
        .args(["run", "--thinking", "high", "hi"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("google done"));
    let body = bodies.lock().unwrap()[0].clone();
    assert!(body.contains("\"thinkingLevel\":\"high\""), "{body}");
}
