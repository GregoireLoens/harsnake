mod common;

use std::fs;
use std::path::Path;

use common::*;
use tempfile::TempDir;

fn simple(dir: &Path, _config: &Path) -> std::path::PathBuf {
    write_scenario(
        dir,
        r#"{"steps":[{"emit":{"text":"Hello test.","stop_reason":"end_turn"}}],"record_requests":"REQ"}"#
            .replace("REQ", &dir.join("requests.jsonl").display().to_string())
            .as_str(),
    )
}

#[test]
fn models_json() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let output = cli_command(tmp.path(), &config, &simple(tmp.path(), &config))
        .args(["models", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["models"][0]["id"], "mock");
}

#[test]
fn run_text() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = simple(tmp.path(), &config);
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "hi"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("Hello test."));
}

#[test]
fn run_ndjson() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = simple(tmp.path(), &config);
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "--output", "ndjson", "hi"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("\"type\":\"turn_started\""));
    assert!(text.contains("\"type\":\"agent_message_chunk\""));
    assert!(text.contains("\"type\":\"turn_finished\""));
}

#[test]
fn run_tool_auto_approve() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[
            {"emit":{"tool_calls":[{"id":"c1","name":"write_file","arguments":{"path":"hello.txt","content":"hello\n"}}]}},
            {"expect":{"last_tool_result_contains":"Wrote"},"emit":{"tool_calls":[{"id":"c2","name":"bash","arguments":{"command":"cat hello.txt"}}]}},
            {"emit":{"text":"done","stop_reason":"end_turn"}}
        ]}"#,
    );
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "write it"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read_to_string(tmp.path().join("hello.txt")).unwrap(),
        "hello\n"
    );
}

#[test]
fn skills_list_and_forced() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    write_skill(
        tmp.path(),
        "demo",
        "A demo skill used by tests.",
        "Follow the demo instructions.",
    );
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[{"emit":{"text":"skill ok","stop_reason":"end_turn"}}],"record_requests":"REQ"}"#
            .replace("REQ", &tmp.path().join("requests.jsonl").display().to_string())
            .as_str(),
    );
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["skills", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        value["skills"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "demo")
    );

    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "--skill", "demo", "use it"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let requests = fs::read_to_string(tmp.path().join("requests.jsonl")).unwrap();
    assert!(requests.contains("Follow the demo instructions."));
}

#[test]
fn skill_slash_command() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    write_skill(tmp.path(), "demo", "A demo skill.", "DEMO BODY");
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[{"emit":{"text":"ok","stop_reason":"end_turn"}}],"record_requests":"REQ"}"#
            .replace(
                "REQ",
                &tmp.path().join("requests.jsonl").display().to_string(),
            )
            .as_str(),
    );
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "/skill:demo do the thing"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let requests = fs::read_to_string(tmp.path().join("requests.jsonl")).unwrap();
    assert!(requests.contains("DEMO BODY"));
    assert!(requests.contains("do the thing"));
}

#[test]
fn unknown_skill_exit_code() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = simple(tmp.path(), &config);
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "--skill", "nope", "hi"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn compaction_events() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 8192, 2048, 2048);
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[
            {"emit":{"tool_calls":[{"id":"c1","name":"bash","arguments":{"command":"head -c 30000 /dev/zero | tr '\\0' 'x'"}}]}},
            {"emit":{"text":"after compaction","stop_reason":"end_turn"}}
        ],"compaction_summary":"Goal: compact test text","record_requests":"REQ"}"#
            .replace("REQ", &tmp.path().join("requests.jsonl").display().to_string())
            .as_str(),
    );
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "--output", "ndjson", "compact"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("compaction_started"), "{text}");
    assert!(text.contains("compaction_finished"), "{text}");
    let requests = fs::read_to_string(tmp.path().join("requests.jsonl")).unwrap();
    assert!(requests.contains("\"purpose\":\"compaction\""));
}

#[test]
fn model_and_thinking_flags() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let mut text = fs::read_to_string(&config).unwrap();
    text.push_str(
        r#"
[[models]]
id = "mock-thinker"
provider = "mock"
model = "mock-thinker"
context_window = 128000
max_output_tokens = 2048
thinking = ["off","low","medium","high"]
default_thinking = "medium"
"#,
    );
    fs::write(&config, text).unwrap();
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[{"emit":{"text":"ok","stop_reason":"end_turn"}}],"record_requests":"REQ"}"#
            .replace(
                "REQ",
                &tmp.path().join("requests.jsonl").display().to_string(),
            )
            .as_str(),
    );
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "--model", "mock-thinker", "--thinking", "high", "hi"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let request = fs::read_to_string(tmp.path().join("requests.jsonl")).unwrap();
    assert!(request.contains("\"model\":\"mock-thinker\""));
    assert!(request.contains("\"thinking\":\"high\""));
}

#[test]
fn agents_md_root_only_and_disable() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    fs::write(tmp.path().join("AGENTS.md"), "ROOT INSTRUCTION").unwrap();
    fs::create_dir_all(tmp.path().join("nested")).unwrap();
    fs::write(tmp.path().join("nested/AGENTS.md"), "NESTED INSTRUCTION").unwrap();
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[{"emit":{"text":"ok","stop_reason":"end_turn"}}],"record_requests":"REQ"}"#
            .replace(
                "REQ",
                &tmp.path().join("requests.jsonl").display().to_string(),
            )
            .as_str(),
    );
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "hi"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let request = fs::read_to_string(tmp.path().join("requests.jsonl")).unwrap();
    assert!(request.contains("ROOT INSTRUCTION"));
    assert!(!request.contains("NESTED INSTRUCTION"));

    fs::remove_file(tmp.path().join("requests.jsonl")).unwrap();
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "--no-instructions", "hi"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let request = fs::read_to_string(tmp.path().join("requests.jsonl")).unwrap();
    assert!(!request.contains("ROOT INSTRUCTION"));
}

#[test]
fn no_skills_disables_metadata() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    write_skill(tmp.path(), "demo", "A demo skill.", "DEMO");
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[{"emit":{"text":"ok","stop_reason":"end_turn"}}],"record_requests":"REQ"}"#
            .replace(
                "REQ",
                &tmp.path().join("requests.jsonl").display().to_string(),
            )
            .as_str(),
    );
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "--no-skills", "hi"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let request = fs::read_to_string(tmp.path().join("requests.jsonl")).unwrap();
    assert!(!request.contains("Available skills"));
}

#[test]
fn max_turn_requests_guard() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[
            {"emit":{"tool_calls":[{"id":"c1","name":"write_file","arguments":{"path":"a.txt","content":"a"}}]}},
            {"emit":{"text":"done","stop_reason":"end_turn"}}
        ]}"#,
    );
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "--max-turn-requests", "1", "loop"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
}
