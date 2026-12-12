mod common;

use std::fs;

use common::*;
use serde_json::Value;
use tempfile::TempDir;

fn scenario_text(dir: &std::path::Path, text: &str) -> std::path::PathBuf {
    write_scenario(
        dir,
        &format!(
            r#"{{"steps":[{{"emit":{{"text":{text:?},"stop_reason":"end_turn"}}}}],"record_requests":{:?}}}"#,
            dir.join("requests.jsonl").display().to_string()
        ),
    )
}

#[test]
fn initialize_capabilities() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = scenario_text(tmp.path(), "ok");
    let mut client = AcpClient::spawn(tmp.path(), &config, &scenario);
    let response = client.initialize(false);
    assert_eq!(response["result"]["protocolVersion"], 1);
    assert_eq!(response["result"]["agentInfo"]["name"], "harsnake");
    assert_eq!(
        response["result"]["agentCapabilities"]["loadSession"],
        false
    );
    assert_eq!(
        response["result"]["agentCapabilities"]["mcpCapabilities"]["http"],
        true
    );
    client.kill();
}

#[test]
fn session_new_config_options_and_set() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = scenario_text(tmp.path(), "ok");
    let mut client = AcpClient::spawn(tmp.path(), &config, &scenario);
    client.initialize(false);
    let response = client.new_session(2, tmp.path());
    let session = response["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string();
    let options = response["result"]["configOptions"].as_array().unwrap();
    assert!(options.iter().any(|o| o["id"] == "model"));
    assert!(options.iter().any(|o| o["id"] == "thought_level"));
    let model = options.iter().find(|o| o["id"] == "model").unwrap();
    assert_eq!(model["options"][0]["value"], "mock/mock");
    assert_eq!(model["options"][0]["_meta"]["provider"], "mock");

    client.send(serde_json::json!({
        "jsonrpc": "2.0", "id": 3, "method": "session/set_config_option",
        "params": {"sessionId": session, "configId": "thought_level", "value": "high"}
    }));
    let response = client.recv();
    let options = response["result"]["configOptions"].as_array().unwrap();
    let thinking = options.iter().find(|o| o["id"] == "thought_level").unwrap();
    assert_eq!(thinking["currentValue"], "high");
    client.kill();
}

#[test]
fn model_change_recomputes_thought_levels() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str(
        r#"
[[models]]
id = "mock-basic"
provider = "mock"
model = "mock-basic"
context_window = 128000
max_output_tokens = 2048
thinking = ["off","low"]
default_thinking = "off"
"#,
    );
    std::fs::write(&config, text).unwrap();
    let scenario = scenario_text(tmp.path(), "ok");
    let mut client = AcpClient::spawn(tmp.path(), &config, &scenario);
    client.initialize(false);
    let response = client.new_session(2, tmp.path());
    let session = response["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string();
    client.send(serde_json::json!({
        "jsonrpc": "2.0", "id": 3, "method": "session/set_config_option",
        "params": {"sessionId": session, "configId": "model", "value": "mock/mock-basic"}
    }));
    let response = client.recv();
    let options = response["result"]["configOptions"].as_array().unwrap();
    let model = options.iter().find(|o| o["id"] == "model").unwrap();
    assert_eq!(model["currentValue"], "mock/mock-basic");
    let thinking = options.iter().find(|o| o["id"] == "thought_level").unwrap();
    let values = thinking["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|option| option["value"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(values, ["off", "low"]);
    client.kill();
}

#[test]
fn subagent_appears_as_tool_call() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[
            {"prompt_contains":"delegate","emit":{"tool_calls":[{"id":"s1","name":"spawn_agent","arguments":{"description":"look","prompt":"investigate","agent":"explore"}}]}},
            {"prompt_contains":"investigate","emit":{"text":"child findings","stop_reason":"end_turn"}},
            {"prompt_contains":"delegate","emit":{"text":"parent done","stop_reason":"end_turn"}}
        ]}"#,
    );
    let mut client = AcpClient::spawn(tmp.path(), &config, &scenario);
    client.initialize(false);
    let response = client.new_session(2, tmp.path());
    let session = response["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string();
    client.prompt(3, &session, "delegate");
    let (response, updates) = client.wait_response(3);
    assert_eq!(response["result"]["stopReason"], "end_turn");
    assert!(updates.iter().any(|update| {
        let update = &update["params"]["update"];
        update["sessionUpdate"] == "tool_call"
            && update["name"] == "spawn_agent"
            && update["title"] == "Subagent: look"
    }));
    assert!(updates.iter().any(|update| {
        let update = &update["params"]["update"];
        update["sessionUpdate"] == "tool_call_update"
            && update["toolCallId"] == "s1"
            && update["status"] == "completed"
    }));
    client.kill();
}

#[test]
fn prompt_tool_and_updates() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[
            {"emit":{"text":"Writing.","tool_calls":[{"id":"c1","name":"write_file","arguments":{"path":"acp.txt","content":"acp"}}]}},
            {"emit":{"text":"done","stop_reason":"end_turn"}}
        ]}"#,
    );
    let mut client = AcpClient::spawn(tmp.path(), &config, &scenario);
    client.initialize(false);
    let response = client.new_session(2, tmp.path());
    let session = response["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string();
    client.prompt(3, &session, "write");
    let (response, updates) = client.wait_response(3);
    assert_eq!(response["result"]["stopReason"], "end_turn");
    assert!(
        updates
            .iter()
            .any(|u| u["params"]["update"]["sessionUpdate"] == "tool_call")
    );
    assert!(updates.iter().any(|u| {
        let update = &u["params"]["update"];
        update["sessionUpdate"] == "tool_call_update" && update["status"] == "completed"
    }));
    assert_eq!(
        fs::read_to_string(tmp.path().join("acp.txt")).unwrap(),
        "acp"
    );
    client.kill();
}

#[test]
fn skills_commands_and_tool() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    write_skill(tmp.path(), "demo", "A demo skill.", "DEMO BODY");
    let scenario = write_scenario(
        tmp.path(),
        &format!(
            r#"{{"steps":[
                {{"emit":{{"tool_calls":[{{"id":"s1","name":"skill","arguments":{{"name":"demo"}}}}]}}}},
                {{"expect":{{"last_tool_result_contains":"DEMO BODY"}},"emit":{{"text":"done","stop_reason":"end_turn"}}}}
            ],"record_requests":{:?}}}"#,
            tmp.path().join("requests.jsonl").display().to_string()
        ),
    );
    let mut client = AcpClient::spawn(tmp.path(), &config, &scenario);
    client.initialize(false);
    let response = client.new_session(2, tmp.path());
    let session = response["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string();
    let commands = client.recv();
    assert_eq!(
        commands["params"]["update"]["sessionUpdate"],
        "available_commands_update"
    );
    assert!(
        commands["params"]["update"]["availableCommands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["name"] == "skill:demo")
    );
    client.prompt(3, &session, "use skill");
    let (response, updates) = client.wait_response(3);
    assert_eq!(response["result"]["stopReason"], "end_turn");
    assert!(
        updates
            .iter()
            .any(|u| u["params"]["update"]["sessionUpdate"] == "tool_call")
    );
    client.kill();
}

#[test]
fn compaction_updates_with_capability() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 8192, 2048, 2048);
    let scenario = write_scenario(
        tmp.path(),
        &format!(
            r#"{{"steps":[
                {{"emit":{{"tool_calls":[{{"id":"c1","name":"bash","arguments":{{"command":"head -c 30000 /dev/zero | tr '\\0' 'x'"}}}}]}}}},
                {{"emit":{{"text":"after compaction","stop_reason":"end_turn"}}}}
            ],"compaction_summary":"Goal: compact test text","record_requests":{:?}}}"#,
            tmp.path().join("requests.jsonl").display().to_string()
        ),
    );
    let mut client = AcpClient::spawn(tmp.path(), &config, &scenario);
    let init = client.initialize(true);
    assert_eq!(init["result"]["protocolVersion"], 1);
    let response = client.new_session(2, tmp.path());
    let session = response["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string();
    client.prompt(3, &session, "compact");
    let (response, updates) = client.wait_response(3);
    assert_eq!(response["result"]["stopReason"], "end_turn");
    let compaction: Vec<&Value> = updates
        .iter()
        .filter(|u| {
            u["params"]["update"]["sessionUpdate"]
                .as_str()
                .unwrap_or("")
                .starts_with("compaction")
        })
        .collect();
    assert!(!compaction.is_empty(), "no compaction update: {updates:?}");
    client.kill();
}

#[test]
fn rejects_unsupported_prompt_content() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = scenario_text(tmp.path(), "ok");
    let mut client = AcpClient::spawn(tmp.path(), &config, &scenario);
    client.initialize(false);
    let response = client.new_session(2, tmp.path());
    let session = response["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string();
    client.send(serde_json::json!({
        "jsonrpc": "2.0", "id": 3, "method": "session/prompt",
        "params": {"sessionId": session, "prompt": [{"type": "image", "data": "", "mimeType": "image/png"}]}
    }));
    let (response, _) = client.wait_response(3);
    assert_eq!(response["error"]["code"], -32602);
    client.kill();
}

#[test]
fn rejects_unknown_skill_command() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = scenario_text(tmp.path(), "ok");
    let mut client = AcpClient::spawn(tmp.path(), &config, &scenario);
    client.initialize(false);
    let response = client.new_session(2, tmp.path());
    let session = response["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string();
    client.prompt(3, &session, "/skill:nope do it");
    let (response, _) = client.wait_response(3);
    assert_eq!(response["error"]["code"], -32602);
    client.kill();
}

#[test]
fn cancel_turn() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[{"emit":{"tool_calls":[{"id":"c1","name":"bash","arguments":{"command":"sleep 30"}}]}},{"emit":{"text":"late","stop_reason":"end_turn"}}]}"#,
    );
    let mut client = AcpClient::spawn(tmp.path(), &config, &scenario);
    client.initialize(false);
    let response = client.new_session(2, tmp.path());
    let session = response["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string();
    client.prompt(3, &session, "sleep");
    // Wait until the bash call is in progress, then cancel.
    loop {
        let msg = client.recv();
        if msg.get("id").and_then(Value::as_u64) == Some(3) {
            assert_eq!(msg["result"]["stopReason"], "cancelled");
            break;
        }
        if msg["params"]["update"]["sessionUpdate"] == "tool_call_update"
            && msg["params"]["update"]["status"] == "in_progress"
        {
            client.send(serde_json::json!({
                "jsonrpc": "2.0", "method": "session/cancel",
                "params": {"sessionId": session}
            }));
        }
    }
    client.kill();
}

#[test]
fn large_catalog_has_no_artificial_cap() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let mut text = std::fs::read_to_string(&config).unwrap();
    for index in 0..1000 {
        text.push_str(&format!(
            r#"
[[models]]
id = "mock/model-{index}"
provider = "mock"
model = "model-{index}"
context_window = 128000
max_output_tokens = 2048
thinking = ["off"]
"#
        ));
    }
    std::fs::write(&config, text).unwrap();
    let scenario = scenario_text(tmp.path(), "ok");
    let mut client = AcpClient::spawn(tmp.path(), &config, &scenario);
    client.initialize(false);
    let response = client.new_session(2, tmp.path());
    let options = response["result"]["configOptions"].as_array().unwrap();
    let model = options
        .iter()
        .find(|option| option["id"] == "model")
        .unwrap();
    assert_eq!(model["options"].as_array().unwrap().len(), 1001);
    client.kill();
}
