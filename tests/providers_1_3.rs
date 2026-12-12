use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;

use harsnake::auth;
use harsnake::catalog;
use harsnake::config::{
    ApiKind, AuthMode, Config, ModelSource, OAuthConfig, ProviderConfig, ThinkingFormat,
};
use serial_test::serial;
use tempfile::TempDir;

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
}

fn start_models_server() -> (u16, Arc<Mutex<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let request = Arc::new(Mutex::new(String::new()));
    let captured = request.clone();
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 4096];
            while !buffer.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buffer.extend_from_slice(&chunk[..n]);
            }
            *captured.lock().unwrap() = String::from_utf8_lossy(&buffer).to_string();
            let body = r#"{"data":[
                {"id":"alpha","name":"Alpha Model","context_length":123456,"max_completion_tokens":4096,"supported_parameters":["reasoning","reasoning_effort"]},
                {"id":"beta","name":"Beta Model","context_length":32000,"max_output_tokens":2048}
            ]}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
        }
    });
    (port, request)
}

#[test]
#[serial]
fn config_13_parses_api_auth_and_rich_thinking() {
    let tmp = TempDir::new().unwrap();
    let config = tmp.path().join("harsnake.toml");
    write(
        &config,
        r#"default_model = "demo"
default_thinking = "low"

[providers.demo]
api = "openai-responses"
base_url = "https://example.test/v1"
auth = "headers"
models = "dynamic"
headers = { "X-Org" = "$DEMO_ORG" }

[[models]]
id = "demo"
provider = "demo"
model = "demo"
context_window = 64000
max_output_tokens = 8192
thinking = { levels = ["minimal", "low", "medium", "high", "xhigh", "max"], default = "medium", format = "openai-responses", provider_values = { xhigh = "high", max = "high" } }
"#,
    );
    unsafe {
        std::env::set_var("HARSNAKE_CONFIG", &config);
        std::env::set_var("HARSNAKE_AUTH_FILE", tmp.path().join("auth.json"));
        std::env::set_var("DEMO_ORG", "org-1");
    }
    let cfg = Config::load(tmp.path()).unwrap();
    assert_eq!(cfg.default_model, "demo/demo");
    assert!(cfg.model("demo").is_some(), "short alias must resolve");
    let model = cfg.model("demo/demo").unwrap();
    assert_eq!(
        model.thinking.levels,
        ["minimal", "low", "medium", "high", "xhigh", "max"]
    );
    assert_eq!(model.thinking.default.as_deref(), Some("medium"));
    assert!(model.thinking.always_thinking);
    assert_eq!(model.provider_value("xhigh").as_deref(), Some("high"));
    assert_eq!(model.effective_format(), ThinkingFormat::OpenaiResponses);
    let provider = cfg.provider(model).unwrap();
    assert_eq!(provider.effective_api(), ApiKind::OpenaiResponses);
    assert_eq!(provider.effective_auth(), AuthMode::Headers);
    unsafe {
        std::env::remove_var("HARSNAKE_CONFIG");
        std::env::remove_var("HARSNAKE_AUTH_FILE");
        std::env::remove_var("DEMO_ORG");
    }
}

#[test]
#[serial]
fn discovery_refreshes_cache_and_lists_all_models() {
    let tmp = TempDir::new().unwrap();
    let (port, request) = start_models_server();
    let config = tmp.path().join("harsnake.toml");
    write(
        &config,
        &format!(
            r#"default_thinking = "off"

[providers.demo]
api = "openai-completions"
base_url = "http://127.0.0.1:{port}/v1"
auth = "none"
models = "dynamic"
models_url = "http://127.0.0.1:{port}/v1/models"
"#
        ),
    );
    let cache = tmp.path().join("cache");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_harsnake"))
        .current_dir(tmp.path())
        .env("HARSNAKE_CONFIG", &config)
        .env("HARSNAKE_CACHE_DIR", &cache)
        .env("HARSNAKE_AUTH_FILE", tmp.path().join("auth.json"))
        .args(["models", "--refresh", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let models = value["models"].as_array().unwrap();
    assert_eq!(models.len(), 2, "{value}");
    let alpha = models.iter().find(|m| m["id"] == "demo/alpha").unwrap();
    assert_eq!(alpha["context_window"], 123456);
    assert_eq!(alpha["source"], "discovered");
    assert_eq!(alpha["thinking"]["levels"][0], "off");
    assert!(
        alpha["thinking"]["levels"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "xhigh")
    );
    let request = request.lock().unwrap().clone();
    assert!(request.starts_with("GET /v1/models"), "{request}");

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_harsnake"))
        .current_dir(tmp.path())
        .env("HARSNAKE_CONFIG", &config)
        .env("HARSNAKE_CACHE_DIR", &cache)
        .env("HARSNAKE_AUTH_FILE", tmp.path().join("auth.json"))
        .args(["models", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["models"].as_array().unwrap().len(), 2);
}

#[test]
#[serial]
fn discovery_follows_pagination() {
    let tmp = TempDir::new().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let captured = requests.clone();
    thread::spawn(move || {
        for index in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 4096];
            while !buffer.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buffer.extend_from_slice(&chunk[..n]);
            }
            let request = String::from_utf8_lossy(&buffer).to_string();
            captured.lock().unwrap().push(request.clone());
            let body = if index == 0 {
                r#"{"data":[{"id":"page-one"}],"has_more":true,"last_id":"page-one"}"#
            } else {
                assert!(request.contains("after=page-one"), "{request}");
                r#"{"data":[{"id":"page-two"}],"has_more":false}"#
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
        }
    });
    let config = tmp.path().join("harsnake.toml");
    write(
        &config,
        &format!(
            r#"[providers.demo]
api = "openai-completions"
base_url = "http://127.0.0.1:{port}/v1"
auth = "none"
models = "dynamic"
models_url = "http://127.0.0.1:{port}/v1/models"
"#
        ),
    );
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_harsnake"))
        .current_dir(tmp.path())
        .env("HARSNAKE_CONFIG", &config)
        .env("HARSNAKE_CACHE_DIR", tmp.path().join("cache"))
        .env("HARSNAKE_AUTH_FILE", tmp.path().join("auth.json"))
        .args(["models", "--refresh", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["models"].as_array().unwrap().len(), 2, "{value}");
    assert_eq!(requests.lock().unwrap().len(), 2);
}

#[test]
#[serial]
fn discovery_merges_builtin_and_explicit_overrides() {
    let tmp = TempDir::new().unwrap();
    let config = tmp.path().join("harsnake.toml");
    write(
        &config,
        r#"default_model = "opencode-go/deepseek-v4.1-flash"

[providers.opencode-go]
api_key_env = "NOPE"
models = "builtin"

[[models]]
id = "opencode-go/deepseek-v4.1-flash"
provider = "opencode-go"
model = "deepseek-v4.1-flash"
display_name = "Custom Name"
context_window = 64000
max_output_tokens = 4096
thinking = ["off", "low", "high"]
"#,
    );
    unsafe {
        std::env::set_var("HARSNAKE_CONFIG", &config);
        std::env::set_var("HARSNAKE_CACHE_DIR", tmp.path().join("cache"));
    }
    let cfg = Config::load(tmp.path()).unwrap();
    let model = cfg.model("opencode-go/deepseek-v4.1-flash").unwrap();
    assert_eq!(model.display_name(), "Custom Name");
    assert_eq!(model.context_window, 64000);
    assert_eq!(model.thinking.levels, ["off", "low", "high"]);
    assert!(cfg.models.iter().any(|m| m.model == "glm-5.3-flash"));
    assert_eq!(model.source, ModelSource::Explicit);
    unsafe {
        std::env::remove_var("HARSNAKE_CONFIG");
        std::env::remove_var("HARSNAKE_CACHE_DIR");
    }
}

#[test]
#[serial]
fn auth_resolution_precedence_and_command_headers() {
    let tmp = TempDir::new().unwrap();
    let auth_file = tmp.path().join("auth.json");
    unsafe {
        std::env::set_var("HARSNAKE_AUTH_FILE", &auth_file);
        std::env::set_var("DEMO_KEY", "env-key");
        std::env::set_var("DEMO_HEADER", "header-value");
    }
    auth::set_api_key("demo", "stored-key").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&auth_file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let provider = ProviderConfig {
        name: None,
        kind: None,
        api: Some(ApiKind::OpenaiCompletions),
        base_url: "http://127.0.0.1:1/v1".into(),
        auth: Some(AuthMode::ApiKey),
        api_key: None,
        runtime_api_key: None,
        api_key_env: Some("DEMO_KEY".into()),
        api_key_command: Some("printf command-key".into()),
        headers_env: Default::default(),
        headers: [("X-Test".to_string(), "$DEMO_HEADER".to_string())]
            .into_iter()
            .collect(),
        models: ModelSource::Dynamic,
        models_url: None,
        enabled: true,
        oauth: None,
        compat: Default::default(),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let resolved = runtime.block_on(auth::resolve(&provider, "demo")).unwrap();
    assert_eq!(resolved.api_key.as_deref(), Some("stored-key"));
    assert_eq!(resolved.source, "stored");
    assert!(
        resolved
            .headers
            .iter()
            .any(|(k, v)| k == "X-Test" && v == "header-value")
    );

    let mut runtime_provider = provider.clone();
    runtime_provider.runtime_api_key = Some("runtime-key".into());
    let resolved = runtime
        .block_on(auth::resolve(&runtime_provider, "demo"))
        .unwrap();
    assert_eq!(resolved.api_key.as_deref(), Some("runtime-key"));
    assert_eq!(resolved.source, "runtime");

    let mut command_provider = provider.clone();
    command_provider.api_key_env = None;
    auth::logout("demo").unwrap();
    let resolved = runtime
        .block_on(auth::resolve(&command_provider, "demo"))
        .unwrap();
    assert_eq!(resolved.api_key.as_deref(), Some("command-key"));
    assert_eq!(resolved.source, "command");

    unsafe {
        std::env::remove_var("HARSNAKE_AUTH_FILE");
        std::env::remove_var("DEMO_KEY");
        std::env::remove_var("DEMO_HEADER");
    }
}

fn oauth_provider(device_url: String, token_url: String) -> OAuthConfig {
    OAuthConfig {
        authorization_url: String::new(),
        token_url,
        device_authorization_url: Some(device_url),
        client_id: "client".into(),
        scopes: vec!["read".into()],
        audience: None,
        redirect_uri: None,
        extra_auth_params: Default::default(),
        token_auth_method: Some("none".into()),
    }
}

#[test]
#[serial]
fn oauth_device_flow_and_refresh() {
    let tmp = TempDir::new().unwrap();
    unsafe {
        std::env::set_var("HARSNAKE_AUTH_FILE", tmp.path().join("auth.json"));
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for index in 0..3 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 4096];
            while !buffer.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buffer.extend_from_slice(&chunk[..n]);
            }
            let text = String::from_utf8_lossy(&buffer).to_string();
            let body = if index == 0 {
                r#"{"device_code":"dev-1","user_code":"ABCD","verification_uri":"https://example.test/device","interval":1,"expires_in":30}"#.to_string()
            } else if index == 1 {
                r#"{"access_token":"access-1","refresh_token":"refresh-1","expires_in":3600,"token_type":"Bearer","account":{"email":"a@b.test"}}"#.to_string()
            } else {
                assert!(text.contains("grant_type=refresh_token"), "{text}");
                r#"{"access_token":"access-2","refresh_token":"refresh-2","expires_in":3600,"token_type":"Bearer"}"#.to_string()
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
        }
    });
    let oauth = oauth_provider(
        format!("http://127.0.0.1:{port}/device"),
        format!("http://127.0.0.1:{port}/token"),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let stored = runtime.block_on(auth::login_oauth("demo", &oauth)).unwrap();
    assert_eq!(stored.access_token.as_deref(), Some("access-1"));
    assert_eq!(stored.account.as_deref(), Some("a@b.test"));

    let mut file = auth::load().unwrap();
    file.providers.get_mut("demo").unwrap().expires_at = Some(1);
    auth::save(&file).unwrap();

    let provider = ProviderConfig {
        name: None,
        kind: None,
        api: Some(ApiKind::OpenaiCompletions),
        base_url: "http://127.0.0.1:1/v1".into(),
        auth: Some(AuthMode::OAuth),
        api_key: None,
        runtime_api_key: None,
        api_key_env: None,
        api_key_command: None,
        headers_env: Default::default(),
        headers: Default::default(),
        models: ModelSource::Dynamic,
        models_url: None,
        enabled: true,
        oauth: Some(oauth),
        compat: Default::default(),
    };
    let resolved = runtime.block_on(auth::resolve(&provider, "demo")).unwrap();
    assert_eq!(resolved.api_key.as_deref(), Some("access-2"));
    let file = auth::load().unwrap();
    assert_eq!(
        file.providers["demo"].refresh_token.as_deref(),
        Some("refresh-2")
    );
    unsafe {
        std::env::remove_var("HARSNAKE_AUTH_FILE");
    }
}

#[test]
#[serial]
fn builtin_catalog_contains_13_providers() {
    let ids = catalog::provider_catalog()
        .into_iter()
        .map(|provider| provider.id)
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        [
            "openai",
            "openrouter",
            "opencode-go",
            "deepseek",
            "mistral",
            "local"
        ]
    );
}
