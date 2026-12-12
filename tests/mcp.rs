mod common;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use common::*;
use tempfile::TempDir;

fn append_mcp(config: &Path, section: &str) {
    let mut text = std::fs::read_to_string(config).unwrap();
    text.push_str(section);
    text.push('\n');
    std::fs::write(config, text).unwrap();
}

#[test]
fn mcp_stdio_tool() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let script = tmp.path().join("mcp_echo.py");
    std::fs::write(
        &script,
        r#"import sys, json
for line in sys.stdin:
    line=line.strip()
    if not line: continue
    try: msg=json.loads(line)
    except Exception: continue
    if 'id' not in msg: continue
    mid=msg['id']; method=msg.get('method')
    if method=='initialize':
        result={'protocolVersion':'2025-06-18','capabilities':{'tools':{}},'serverInfo':{'name':'echo','version':'1'}}
    elif method=='tools/list':
        result={'tools':[{'name':'echo','description':'Echo','inputSchema':{'type':'object','properties':{'text':{'type':'string'}},'required':['text']}}]}
    elif method=='tools/call':
        result={'content':[{'type':'text','text':str(msg.get('params',{}).get('arguments',{}).get('text',''))}]}
    else: result={}
    print(json.dumps({'jsonrpc':'2.0','id':mid,'result':result}),flush=True)
"#,
    )
    .unwrap();
    append_mcp(
        &config,
        &format!(
            "[mcp.echo]\ntransport = \"stdio\"\ncommand = \"python3\"\nargs = [{:?}]\nenabled = true\n",
            script.display().to_string()
        ),
    );
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[
            {"emit":{"tool_calls":[{"id":"m1","name":"mcp__echo__echo","arguments":{"text":"hello mcp"}}]}},
            {"expect":{"last_tool_result_contains":"hello mcp"},"emit":{"text":"mcp stdio ok","stop_reason":"end_turn"}}
        ]}"#,
    );
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "mcp"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("mcp stdio ok"));
}

fn start_http_mcp() -> (u16, Arc<AtomicBool>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    thread::spawn(move || {
        while !stop_thread.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let mut buffer = Vec::new();
                    let mut chunk = [0u8; 4096];
                    loop {
                        let n = match stream.read(&mut chunk) {
                            Ok(0) => break,
                            Ok(n) => n,
                            Err(_) => break,
                        };
                        buffer.extend_from_slice(&chunk[..n]);
                        if let Some(pos) = find_headers_end(&buffer) {
                            let headers = String::from_utf8_lossy(&buffer[..pos]).to_lowercase();
                            let len = headers
                                .lines()
                                .find_map(|l| l.strip_prefix("content-length:"))
                                .and_then(|v| v.trim().parse::<usize>().ok())
                                .unwrap_or(0);
                            if buffer.len() >= pos + 4 + len {
                                let body = &buffer[pos + 4..pos + 4 + len];
                                let response = handle_json(body);
                                let payload = serde_json::to_vec(&response).unwrap();
                                let _ = write!(
                                    stream,
                                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    payload.len()
                                );
                                let _ = stream.write_all(&payload);
                                break;
                            }
                        }
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });
    (port, stop)
}

fn find_headers_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|w| w == b"\r\n\r\n")
}

fn handle_json(body: &[u8]) -> serde_json::Value {
    let msg: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    if msg.get("id").is_none() {
        return serde_json::json!({});
    }
    let id = msg["id"].clone();
    let method = msg.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let result = match method {
        "initialize" => serde_json::json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "http-echo", "version": "1"}
        }),
        "tools/list" => serde_json::json!({
            "tools": [{
                "name": "echo",
                "description": "Echo",
                "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}
            }]
        }),
        "tools/call" => {
            let text = msg
                .get("params")
                .and_then(|p| p.get("arguments"))
                .and_then(|a| a.get("text"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            serde_json::json!({"content": [{"type": "text", "text": text}]})
        }
        _ => serde_json::json!({}),
    };
    serde_json::json!({"jsonrpc": "2.0", "id": id, "result": result})
}

#[test]
fn mcp_http_tool() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let (port, stop) = start_http_mcp();
    append_mcp(
        &config,
        &format!(
            "[mcp.http_echo]\ntransport = \"http\"\nurl = \"http://127.0.0.1:{port}\"\nenabled = true\n"
        ),
    );
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[
            {"emit":{"tool_calls":[{"id":"m1","name":"mcp__http_echo__echo","arguments":{"text":"hello http mcp"}}]}},
            {"expect":{"last_tool_result_contains":"hello http mcp"},"emit":{"text":"mcp http ok","stop_reason":"end_turn"}}
        ]}"#,
    );
    let output = cli_command(tmp.path(), &config, &scenario)
        .args(["run", "mcp http"])
        .output()
        .unwrap();
    stop.store(true, Ordering::SeqCst);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("mcp http ok"));
}
