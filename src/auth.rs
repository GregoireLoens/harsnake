use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use url::Url;

use crate::config::{AuthMode, OAuthConfig, ProviderConfig};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AuthFile {
    #[serde(default)]
    pub providers: BTreeMap<String, StoredAuth>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StoredAuth {
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_at: Option<u64>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub token_type: Option<String>,
}

impl StoredAuth {
    fn is_oauth(&self) -> bool {
        self.access_token.is_some() || self.refresh_token.is_some()
    }

    fn expired(&self) -> bool {
        self.expires_at
            .map(|at| at <= now_unix().saturating_add(60))
            .unwrap_or(false)
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedAuth {
    pub mode: AuthMode,
    pub source: String,
    pub bearer: Option<String>,
    pub api_key: Option<String>,
    pub headers: Vec<(String, String)>,
}

impl ResolvedAuth {
    pub fn is_empty(&self) -> bool {
        self.bearer.is_none()
            && self.api_key.is_none()
            && self.headers.is_empty()
            && self.mode != AuthMode::OAuth
    }

    pub fn redacted_summary(&self) -> Value {
        json!({
            "mode": format!("{:?}", self.mode).to_lowercase(),
            "source": self.source,
            "credential": !self.is_empty()
        })
    }
}

pub fn auth_path() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("HARSNAKE_AUTH_FILE") {
        if !path.is_empty() {
            return Some(PathBuf::from(path));
        }
    }
    dirs::config_dir().map(|dir| dir.join("harsnake").join("auth.json"))
}

pub fn load() -> Result<AuthFile> {
    let Some(path) = auth_path() else {
        return Ok(AuthFile::default());
    };
    if !path.is_file() {
        return Ok(AuthFile::default());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path)?.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            bail!(
                "{} is readable by group/other (mode {:o}); run `chmod 600 {}`",
                path.display(),
                mode,
                path.display()
            );
        }
    }
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("reading auth file {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("parsing auth file {}", path.display()))
}

pub fn save(file: &AuthFile) -> Result<()> {
    let Some(path) = auth_path() else {
        bail!("cannot determine auth file location");
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec_pretty(file)?)
        .with_context(|| format!("writing auth file {}", tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, &path)
        .with_context(|| format!("replacing auth file {}", path.display()))?;
    Ok(())
}

pub fn set_api_key(provider: &str, key: &str) -> Result<()> {
    if key.trim().is_empty() {
        bail!("API key is empty");
    }
    let mut file = load()?;
    file.providers.insert(
        provider.to_string(),
        StoredAuth {
            mode: "api_key".into(),
            api_key: Some(key.trim().to_string()),
            ..Default::default()
        },
    );
    save(&file)
}

pub fn set_oauth(provider: &str, auth: StoredAuth) -> Result<()> {
    let mut file = load()?;
    file.providers.insert(provider.to_string(), auth);
    save(&file)
}

pub fn logout(provider: &str) -> Result<bool> {
    let mut file = load()?;
    let removed = file.providers.remove(provider).is_some();
    if removed {
        save(&file)?;
    }
    Ok(removed)
}

pub async fn resolve(provider_cfg: &ProviderConfig, provider_id: &str) -> Result<ResolvedAuth> {
    let mut stored = load()?
        .providers
        .get(provider_id)
        .cloned()
        .unwrap_or_default();
    let runtime_key = provider_cfg
        .runtime_api_key
        .clone()
        .filter(|key| !key.is_empty());
    let mode = if runtime_key.is_some() {
        AuthMode::ApiKey
    } else if stored.is_oauth() {
        AuthMode::OAuth
    } else {
        provider_cfg.effective_auth()
    };
    let mut headers = resolve_headers(provider_cfg)?;
    if let Some(key) = runtime_key {
        return Ok(ResolvedAuth {
            mode: AuthMode::ApiKey,
            source: "runtime".into(),
            bearer: Some(key.clone()),
            api_key: Some(key),
            headers,
        });
    }

    match mode {
        AuthMode::None => Ok(ResolvedAuth {
            mode,
            source: "none".into(),
            bearer: None,
            api_key: None,
            headers,
        }),
        AuthMode::Headers => {
            if headers.is_empty() {
                bail!("provider '{provider_id}' uses header auth but declares no headers");
            }
            Ok(ResolvedAuth {
                mode,
                source: "config_headers".into(),
                bearer: header_value(&headers, "authorization")
                    .map(|v| v.trim_start_matches("Bearer ").to_string()),
                api_key: header_value(&headers, "x-api-key"),
                headers: std::mem::take(&mut headers),
            })
        }
        AuthMode::OAuth => {
            if stored.is_oauth() && stored.expired() {
                let oauth = provider_cfg
                    .oauth
                    .as_ref()
                    .context("provider uses OAuth but has no OAuth configuration")?;
                stored = refresh_oauth(provider_id, oauth, &stored).await?;
            }
            let token = stored
                .access_token
                .clone()
                .or_else(|| stored.api_key.clone())
                .or_else(|| provider_cfg.api_key.clone());
            let Some(token) = token else {
                bail!(
                    "provider '{provider_id}' requires OAuth; run `harsnake auth login {provider_id} --mode oauth`"
                );
            };
            if stored.expired() && stored.access_token.is_some() {
                bail!(
                    "OAuth token for provider '{provider_id}' is expired and has no refresh token; re-run auth login"
                );
            }
            if !has_header(&headers, "authorization") {
                headers.push(("authorization".into(), format!("Bearer {token}")));
            }
            Ok(ResolvedAuth {
                mode,
                source: if stored.account.is_some() {
                    format!(
                        "oauth:{}",
                        stored.account.clone().unwrap_or_else(|| "account".into())
                    )
                } else {
                    "oauth".into()
                },
                bearer: Some(token.clone()),
                api_key: Some(token),
                headers,
            })
        }
        AuthMode::Command | AuthMode::ApiKey => {
            let key = stored
                .api_key
                .clone()
                .filter(|v| !v.is_empty())
                .or_else(|| provider_cfg.api_key.clone().filter(|v| !v.is_empty()));
            let (key, source) = if let Some(key) = key {
                (Some(key), "stored")
            } else if let Some(command) = &provider_cfg.api_key_command {
                (Some(run_command(command)?), "command")
            } else if let Some(env) = &provider_cfg.api_key_env {
                (std::env::var(env).ok().filter(|v| !v.is_empty()), "env")
            } else {
                (None, "missing")
            };
            if key.is_none() {
                bail!(
                    "provider '{provider_id}' has no API key; run `harsnake auth login {provider_id} --mode api-key` or set {}",
                    provider_cfg
                        .api_key_env
                        .as_deref()
                        .unwrap_or("the provider API key environment variable")
                );
            }
            Ok(ResolvedAuth {
                mode,
                source: source.into(),
                bearer: key.clone(),
                api_key: key,
                headers,
            })
        }
    }
}

pub fn resolve_sync(provider_cfg: &ProviderConfig, provider_id: &str) -> Result<ResolvedAuth> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(resolve(provider_cfg, provider_id))
}

fn resolve_headers(provider: &ProviderConfig) -> Result<Vec<(String, String)>> {
    let mut headers = Vec::new();
    for (name, value) in &provider.headers {
        let value = interpolate_value(value)?;
        if !value.is_empty() {
            headers.push((name.clone(), value));
        }
    }
    for (name, env) in &provider.headers_env {
        if let Ok(value) = std::env::var(env) {
            if !value.is_empty() {
                headers.push((name.clone(), value));
            }
        }
    }
    Ok(headers)
}

fn interpolate_value(value: &str) -> Result<String> {
    if let Some(command) = value.strip_prefix('!') {
        run_command(command)
    } else if let Some(var) = value.strip_prefix('$') {
        Ok(std::env::var(var).unwrap_or_default())
    } else {
        Ok(value.to_string())
    }
}

fn run_command(command: &str) -> Result<String> {
    let command = command.strip_prefix('!').unwrap_or(command);
    let output = std::process::Command::new("/bin/sh")
        .arg("-lc")
        .arg(command)
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("running credential command: {command}"))?;
    if !output.status.success() {
        bail!(
            "credential command failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if value.is_empty() {
        bail!("credential command returned an empty value");
    }
    Ok(value)
}

fn header_value(headers: &[(String, String)], name: &str) -> Option<String> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.clone())
}

fn has_header(headers: &[(String, String)], name: &str) -> bool {
    headers
        .iter()
        .any(|(key, _)| key.eq_ignore_ascii_case(name))
}

pub fn status() -> Result<Value> {
    let file = load()?;
    let mut providers = Vec::new();
    for (id, auth) in &file.providers {
        providers.push(json!({
            "provider": id,
            "mode": if auth.is_oauth() { "oauth" } else { auth.mode.as_str() },
            "account": auth.account,
            "expires_at": auth.expires_at,
            "expired": auth.is_oauth() && auth.expired(),
            "credential": auth.api_key.is_some() || auth.access_token.is_some()
        }));
    }
    Ok(json!({"auth_file": auth_path().map(|p| p.display().to_string()), "providers": providers}))
}

pub async fn login_oauth(provider_id: &str, oauth: &OAuthConfig) -> Result<StoredAuth> {
    let store = if !oauth.authorization_url.is_empty() {
        pkce_loopback_login(provider_id, oauth).await?
    } else if oauth.device_authorization_url.is_some() {
        device_login(provider_id, oauth).await?
    } else {
        bail!(
            "provider '{provider_id}' OAuth configuration has neither authorization nor device URL"
        );
    };
    set_oauth(provider_id, store.clone())?;
    Ok(store)
}

async fn pkce_loopback_login(provider_id: &str, oauth: &OAuthConfig) -> Result<StoredAuth> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .context("binding OAuth callback listener")?;
    let port = listener.local_addr()?.port();
    let redirect_uri = oauth
        .redirect_uri
        .clone()
        .unwrap_or_else(|| format!("http://127.0.0.1:{port}/callback"));
    let (verifier, challenge) = pkce_pair();
    let state = random_token(24);
    let mut url = Url::parse(&oauth.authorization_url).with_context(|| {
        format!(
            "invalid OAuth authorization URL '{}'",
            oauth.authorization_url
        )
    })?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("response_type", "code");
        if oauth.token_url.contains("openrouter.ai") {
            query.append_pair("callback_url", &redirect_uri);
        } else {
            query.append_pair("redirect_uri", &redirect_uri);
        }
        query.append_pair("state", &state);
        query.append_pair("code_challenge", &challenge);
        query.append_pair("code_challenge_method", "S256");
        if !oauth.client_id.is_empty() {
            query.append_pair("client_id", &oauth.client_id);
        }
        if !oauth.scopes.is_empty() {
            query.append_pair("scope", &oauth.scopes.join(" "));
        }
        if let Some(audience) = &oauth.audience {
            query.append_pair("audience", audience);
        }
        for (key, value) in &oauth.extra_auth_params {
            query.append_pair(key, value);
        }
    }
    eprintln!("Open this URL to authenticate {provider_id}:\n{url}");
    eprintln!(
        "Waiting for the OAuth callback on {redirect_uri} (5 minutes). On a headless machine, paste the full callback URL here."
    );
    open_browser(url.as_str());

    let (stdin_tx, mut stdin_rx) = mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        let stdin = tokio::io::stdin();
        let mut lines = tokio::io::BufReader::new(stdin).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if stdin_tx.send(line).is_err() {
                break;
            }
        }
    });

    let callback = tokio::time::timeout(std::time::Duration::from_secs(300), async {
        loop {
            tokio::select! {
                accepted = listener.accept() => {
                    let (mut stream, _) = accepted?;
                    let mut buffer = vec![0u8; 8192];
                    let n = stream.read(&mut buffer).await?;
                    let request = String::from_utf8_lossy(&buffer[..n]);
                    let target = request
                        .lines()
                        .next()
                        .and_then(|line| line.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let params = parse_callback_params(target)?;
                    let (status, body) = if params.contains_key("error") {
                        (
                            "400 Bad Request",
                            "Authentication failed. You can close this window.",
                        )
                    } else {
                        ("200 OK", "Authentication complete. You can close this window.")
                    };
                    let _ = stream
                        .write_all(
                            format!(
                                "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                body.len()
                            )
                            .as_bytes(),
                        )
                        .await;
                    let _ = stream.shutdown().await;
                    return Ok::<_, anyhow::Error>(params);
                }
                line = stdin_rx.recv() => {
                    if let Some(line) = line {
                        if let Some(params) = parse_pasted_callback(&line) {
                            return Ok::<_, anyhow::Error>(params);
                        }
                    }
                }
            }
        }
    })
    .await
    .context("OAuth callback timed out")??;

    if let Some(error) = callback.get("error") {
        bail!(
            "OAuth authorization failed: {} {}",
            error,
            callback
                .get("error_description")
                .cloned()
                .unwrap_or_default()
        );
    }
    if callback.get("state") != Some(&state) {
        bail!("OAuth state mismatch; authentication aborted");
    }
    let code = callback
        .get("code")
        .context("OAuth callback did not include a code")?;
    let mut form = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code.clone()),
        ("redirect_uri", redirect_uri),
        ("code_verifier", verifier),
    ];
    if !oauth.client_id.is_empty() {
        form.push(("client_id", oauth.client_id.clone()));
    }
    if oauth.token_url.contains("openrouter.ai") {
        form.push(("code_challenge_method", "S256".into()));
    }
    exchange_token(provider_id, oauth, form).await
}

fn parse_callback_params(target: &str) -> Result<BTreeMap<String, String>> {
    let callback =
        Url::parse(&format!("http://127.0.0.1{target}")).context("parsing OAuth callback")?;
    Ok(callback.query_pairs().into_owned().collect())
}

fn parse_pasted_callback(line: &str) -> Option<BTreeMap<String, String>> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let target = if let Some((_, rest)) = line.split_once("://") {
        if let Some((_, path)) = rest.split_once('/') {
            format!("/{path}")
        } else {
            return None;
        }
    } else if line.starts_with('/') {
        line.to_string()
    } else if line.starts_with("code=") || line.starts_with("error=") {
        format!("/callback?{line}")
    } else {
        return None;
    };
    let target = target.strip_prefix("/callback").unwrap_or(&target);
    let query = target.split_once('?').map(|(_, q)| q)?;
    let params = url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect::<BTreeMap<_, _>>();
    (!params.is_empty()).then_some(params)
}

async fn device_login(provider_id: &str, oauth: &OAuthConfig) -> Result<StoredAuth> {
    let device_url = oauth
        .device_authorization_url
        .as_ref()
        .context("missing device authorization URL")?;
    let client = Client::new();
    let mut form = vec![];
    if !oauth.client_id.is_empty() {
        form.push(("client_id", oauth.client_id.clone()));
    }
    if !oauth.scopes.is_empty() {
        form.push(("scope", oauth.scopes.join(" ")));
    }
    let response = client.post(device_url).form(&form).send().await?;
    let status = response.status();
    let value: Value = response.json().await.unwrap_or_default();
    if !status.is_success() {
        bail!("device authorization failed: HTTP {status}: {value}");
    }
    let device_code = value
        .get("device_code")
        .and_then(Value::as_str)
        .context("device authorization response has no device_code")?;
    let user_code = value.get("user_code").and_then(Value::as_str).unwrap_or("");
    let verification_uri = value
        .get("verification_uri")
        .or_else(|| value.get("verification_url"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut interval = value
        .get("interval")
        .and_then(Value::as_u64)
        .unwrap_or(5)
        .max(1);
    let expires_in = value
        .get("expires_in")
        .and_then(Value::as_u64)
        .unwrap_or(600);
    println!("Open {verification_uri} and enter code: {user_code}");
    open_browser(verification_uri);
    let deadline = now_unix() + expires_in;
    loop {
        if now_unix() >= deadline {
            bail!("device authorization expired");
        }
        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
        let mut poll = vec![
            (
                "grant_type",
                "urn:ietf:params:oauth:grant-type:device_code".to_string(),
            ),
            ("device_code", device_code.to_string()),
        ];
        if !oauth.client_id.is_empty() {
            poll.push(("client_id", oauth.client_id.clone()));
        }
        let response = client.post(&oauth.token_url).form(&poll).send().await?;
        let status = response.status();
        let value: Value = response.json().await.unwrap_or_default();
        if status.is_success() {
            return token_value_to_stored(provider_id, &value);
        }
        match value.get("error").and_then(Value::as_str) {
            Some("authorization_pending") => {}
            Some("slow_down") => interval += 2,
            Some("expired_token") => bail!("device authorization expired"),
            Some(error) => bail!(
                "OAuth device login failed: {error} {}",
                value
                    .get("error_description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
            ),
            None => bail!("OAuth device login failed: HTTP {status}: {value}"),
        }
    }
}

async fn exchange_token(
    provider_id: &str,
    oauth: &OAuthConfig,
    form: Vec<(&str, String)>,
) -> Result<StoredAuth> {
    let client = Client::new();
    let response = if oauth.token_url.contains("openrouter.ai") {
        let json = form
            .iter()
            .map(|(key, value)| (key.to_string(), Value::String(value.clone())))
            .collect::<serde_json::Map<_, _>>();
        client.post(&oauth.token_url).json(&json).send().await?
    } else {
        client.post(&oauth.token_url).form(&form).send().await?
    };
    let status = response.status();
    let value: Value = response.json().await.unwrap_or_default();
    if !status.is_success() {
        bail!("OAuth token exchange failed: HTTP {status}: {value}");
    }
    token_value_to_stored(provider_id, &value)
}

fn token_value_to_stored(provider_id: &str, value: &Value) -> Result<StoredAuth> {
    // OpenRouter returns an API key directly.
    if let Some(key) = value
        .get("key")
        .or_else(|| value.get("api_key"))
        .and_then(Value::as_str)
    {
        return Ok(StoredAuth {
            mode: "api_key".into(),
            api_key: Some(key.to_string()),
            account: value
                .get("user")
                .and_then(|u| u.get("email"))
                .and_then(Value::as_str)
                .map(str::to_string),
            ..Default::default()
        });
    }
    let access_token = value
        .get("access_token")
        .and_then(Value::as_str)
        .with_context(|| format!("OAuth response for '{provider_id}' has no access_token"))?;
    let expires_in = value
        .get("expires_in")
        .and_then(Value::as_u64)
        .unwrap_or(3600);
    Ok(StoredAuth {
        mode: "oauth".into(),
        access_token: Some(access_token.to_string()),
        refresh_token: value
            .get("refresh_token")
            .and_then(Value::as_str)
            .map(str::to_string),
        expires_at: Some(now_unix() + expires_in),
        scopes: value
            .get("scope")
            .and_then(Value::as_str)
            .map(|scope| scope.split_whitespace().map(str::to_string).collect())
            .unwrap_or_default(),
        account: value
            .get("account")
            .or_else(|| value.get("user"))
            .and_then(|v| v.get("email").or_else(|| v.get("name")))
            .and_then(Value::as_str)
            .map(str::to_string),
        token_type: value
            .get("token_type")
            .and_then(Value::as_str)
            .map(str::to_string),
        ..Default::default()
    })
}

async fn refresh_oauth(
    provider_id: &str,
    oauth: &OAuthConfig,
    stored: &StoredAuth,
) -> Result<StoredAuth> {
    let Some(refresh_token) = &stored.refresh_token else {
        bail!("OAuth token for '{provider_id}' is expired; re-run auth login");
    };
    let client = Client::new();
    let mut form = vec![
        ("grant_type", "refresh_token".to_string()),
        ("refresh_token", refresh_token.clone()),
    ];
    if !oauth.client_id.is_empty() {
        form.push(("client_id", oauth.client_id.clone()));
    }
    let response = client.post(&oauth.token_url).form(&form).send().await?;
    let status = response.status();
    let value: Value = response.json().await.unwrap_or_default();
    if !status.is_success() {
        bail!(
            "OAuth refresh for '{provider_id}' failed: HTTP {status}: {value}; re-run auth login"
        );
    }
    let mut next = token_value_to_stored(provider_id, &value)?;
    if next.refresh_token.is_none() {
        next.refresh_token = Some(refresh_token.clone());
    }
    if next.account.is_none() {
        next.account = stored.account.clone();
    }
    set_oauth(provider_id, next.clone())?;
    Ok(next)
}

pub fn pkce_pair() -> (String, String) {
    let verifier = random_token(64);
    let digest = Sha256::digest(verifier.as_bytes());
    (verifier, URL_SAFE_NO_PAD.encode(digest))
}

fn random_token(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut buffer);
    URL_SAFE_NO_PAD.encode(buffer)
}

fn open_browser(url: &str) {
    if url.is_empty() {
        return;
    }
    #[cfg(target_os = "linux")]
    let command = "xdg-open";
    #[cfg(target_os = "macos")]
    let command = "open";
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    return;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let _ = std::process::Command::new(command)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_is_derived_from_verifier() {
        let (verifier, challenge) = pkce_pair();
        assert!(verifier.len() >= 43);
        let digest = Sha256::digest(verifier.as_bytes());
        assert_eq!(challenge, URL_SAFE_NO_PAD.encode(digest));
    }
}
