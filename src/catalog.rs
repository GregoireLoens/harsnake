use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::auth;
use crate::config::{
    ApiKind, ModelConfig, ModelCost, ModelSource, OAuthConfig, ProviderConfig, ThinkingConfig,
    ThinkingFormat,
};

#[derive(Debug, Clone)]
pub struct BuiltinProvider {
    pub id: &'static str,
    pub name: &'static str,
    pub api: ApiKind,
    pub base_url: &'static str,
    pub models_url: Option<String>,
    pub api_key_env: Option<String>,
    pub oauth: Option<OAuthConfig>,
}

pub fn builtin_provider(id: &str) -> Option<BuiltinProvider> {
    let provider = match id {
        "openai" => BuiltinProvider {
            id: "openai",
            name: "OpenAI",
            api: ApiKind::OpenaiResponses,
            base_url: "https://api.openai.com/v1",
            models_url: Some("https://api.openai.com/v1/models".into()),
            api_key_env: Some("OPENAI_API_KEY".into()),
            oauth: Some(openai_oauth()),
        },
        "openrouter" => BuiltinProvider {
            id: "openrouter",
            name: "OpenRouter",
            api: ApiKind::OpenaiCompletions,
            base_url: "https://openrouter.ai/api/v1",
            models_url: Some("https://openrouter.ai/api/v1/models/user".into()),
            api_key_env: Some("OPENROUTER_API_KEY".into()),
            oauth: Some(openrouter_oauth()),
        },
        "opencode-go" => BuiltinProvider {
            id: "opencode-go",
            name: "OpenCode Go",
            api: ApiKind::OpenaiCompletions,
            base_url: "https://opencode.ai/inference/go/openai/v1",
            models_url: Some("https://opencode.ai/inference/go/openai/v1/models".into()),
            api_key_env: Some("OPENCODE_GO_API_KEY".into()),
            oauth: None,
        },
        "deepseek" => BuiltinProvider {
            id: "deepseek",
            name: "DeepSeek",
            api: ApiKind::OpenaiCompletions,
            base_url: "https://api.deepseek.com/v1",
            models_url: Some("https://api.deepseek.com/v1/models".into()),
            api_key_env: Some("DEEPSEEK_API_KEY".into()),
            oauth: None,
        },
        "mistral" => BuiltinProvider {
            id: "mistral",
            name: "Mistral",
            api: ApiKind::OpenaiCompletions,
            base_url: "https://api.mistral.ai/v1",
            models_url: Some("https://api.mistral.ai/v1/models".into()),
            api_key_env: Some("MISTRAL_API_KEY".into()),
            oauth: None,
        },
        "local" => BuiltinProvider {
            id: "local",
            name: "Local OpenAI-compatible",
            api: ApiKind::OpenaiCompletions,
            base_url: "http://127.0.0.1:8080/v1",
            models_url: Some("http://127.0.0.1:8080/v1/models".into()),
            api_key_env: None,
            oauth: None,
        },
        _ => return None,
    };
    Some(provider)
}

fn openai_oauth() -> OAuthConfig {
    OAuthConfig {
        authorization_url: "https://auth.openai.com/oauth/authorize".into(),
        token_url: "https://auth.openai.com/oauth/token".into(),
        device_authorization_url: None,
        client_id: "app_EMoamEEZ73f0CkXaXp7hrann".into(),
        scopes: vec![
            "openid".into(),
            "profile".into(),
            "email".into(),
            "offline_access".into(),
        ],
        audience: Some("https://api.openai.com/v1".into()),
        redirect_uri: None,
        extra_auth_params: BTreeMap::new(),
        token_auth_method: Some("none".into()),
    }
}

fn openrouter_oauth() -> OAuthConfig {
    OAuthConfig {
        authorization_url: "https://openrouter.ai/auth".into(),
        token_url: "https://openrouter.ai/api/v1/auth/keys".into(),
        device_authorization_url: None,
        client_id: String::new(),
        scopes: Vec::new(),
        audience: None,
        redirect_uri: None,
        extra_auth_params: BTreeMap::new(),
        token_auth_method: Some("none".into()),
    }
}

pub fn builtin_models(provider: &str) -> Vec<ModelConfig> {
    let mut models = Vec::new();
    match provider {
        "openai" => {
            models.push(model(
                "openai",
                "gpt-6.2-sol",
                "GPT-6.2 Sol",
                400_000,
                128_000,
                reasoning(
                    &["off", "minimal", "low", "medium", "high", "xhigh", "max"],
                    "medium",
                ),
            ));
            models.push(model(
                "openai",
                "gpt-6.2-mini",
                "GPT-6.2 Mini",
                200_000,
                64_000,
                reasoning(&["off", "minimal", "low", "medium", "high"], "low"),
            ));
        }
        "openrouter" => {
            models.push(model(
                "openrouter",
                "openrouter/auto",
                "OpenRouter Auto",
                128_000,
                16_384,
                plain(),
            ));
        }
        "opencode-go" => {
            models.push(model(
                "opencode-go",
                "deepseek-v4.1-flash",
                "DeepSeek V4.1 Flash",
                1_048_576,
                393_216,
                reasoning(&["off", "minimal", "low", "medium", "high"], "medium"),
            ));
            models.push(model(
                "opencode-go",
                "glm-5.3-flash",
                "GLM 5.3 Flash",
                1_048_576,
                131_072,
                reasoning(&["off", "minimal", "low", "medium", "high"], "off"),
            ));
        }
        "deepseek" => {
            models.push(model(
                "deepseek",
                "deepseek-v4.1",
                "DeepSeek V4.1",
                128_000,
                64_000,
                reasoning(&["off", "minimal", "low", "medium", "high"], "medium"),
            ));
        }
        "mistral" => {
            models.push(model(
                "mistral",
                "mistral-large-3",
                "Mistral Large 3",
                128_000,
                32_000,
                plain(),
            ));
            models.push(model(
                "mistral",
                "codestral-3",
                "Codestral 3",
                256_000,
                32_000,
                plain(),
            ));
        }
        _ => {}
    }
    models
}

fn model(
    provider: &str,
    id: &str,
    display: &str,
    context: u64,
    max_output: u64,
    thinking: ThinkingConfig,
) -> ModelConfig {
    let mut model = ModelConfig {
        id: format!("{provider}/{id}"),
        provider: provider.into(),
        model: id.into(),
        display_name: Some(display.into()),
        context_window: context,
        max_output_tokens: max_output,
        thinking,
        default_thinking: None,
        thinking_budgets: BTreeMap::new(),
        reasoning: true,
        input: Some(vec!["text".into()]),
        cost: Some(ModelCost::default()),
        api: None,
        base_url: None,
        headers: BTreeMap::new(),
        source: ModelSource::Builtin,
    };
    if model.thinking.levels == ["off"] {
        model.reasoning = false;
        model.cost = None;
    }
    model
}

fn plain() -> ThinkingConfig {
    ThinkingConfig {
        levels: vec!["off".into()],
        default: Some("off".into()),
        provider_values: BTreeMap::new(),
        budgets: BTreeMap::new(),
        visible: true,
        format: ThinkingFormat::None,
        always_thinking: false,
    }
}

fn reasoning(levels: &[&str], default: &str) -> ThinkingConfig {
    ThinkingConfig {
        levels: levels.iter().map(|level| level.to_string()).collect(),
        default: Some(default.into()),
        provider_values: levels
            .iter()
            .filter(|level| **level != "off")
            .map(|level| (level.to_string(), level.to_string()))
            .collect(),
        budgets: BTreeMap::new(),
        visible: true,
        format: ThinkingFormat::Auto,
        always_thinking: !levels.contains(&"off"),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelCache {
    #[serde(default = "cache_version")]
    pub version: u32,
    #[serde(default)]
    pub fetched_at: u64,
    #[serde(default)]
    pub providers: BTreeMap<String, Vec<CachedModel>>,
}

fn cache_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedModel {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub context_window: Option<u64>,
    #[serde(default)]
    pub max_output_tokens: Option<u64>,
    #[serde(default)]
    pub reasoning: bool,
    #[serde(default)]
    pub thinking_levels: Vec<String>,
    #[serde(default)]
    pub input: Option<Vec<String>>,
    #[serde(default)]
    pub cost: Option<ModelCost>,
}

impl CachedModel {
    pub fn to_model(&self, provider: &str) -> ModelConfig {
        let mut thinking = if self.thinking_levels.is_empty() {
            plain()
        } else {
            ThinkingConfig {
                levels: self.thinking_levels.clone(),
                default: None,
                provider_values: BTreeMap::new(),
                budgets: BTreeMap::new(),
                visible: true,
                format: ThinkingFormat::Auto,
                always_thinking: false,
            }
        };
        if !self.reasoning {
            thinking = plain();
        }
        let mut model = ModelConfig {
            id: format!("{provider}/{}", self.id),
            provider: provider.into(),
            model: self.id.clone(),
            display_name: self.name.clone(),
            context_window: self.context_window.unwrap_or(128_000),
            max_output_tokens: self.max_output_tokens.unwrap_or(8_192),
            thinking,
            default_thinking: None,
            thinking_budgets: BTreeMap::new(),
            reasoning: self.reasoning,
            input: self.input.clone().or_else(|| Some(vec!["text".into()])),
            cost: self.cost.clone(),
            api: None,
            base_url: None,
            headers: BTreeMap::new(),
            source: ModelSource::Dynamic,
        }
        .normalized();
        if !model.reasoning {
            model.thinking = plain();
        }
        model
    }
}

pub fn cache_path() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("HARSNAKE_CACHE_DIR") {
        if !dir.is_empty() {
            return Some(PathBuf::from(dir).join("models.json"));
        }
    }
    dirs::cache_dir().map(|dir| dir.join("harsnake").join("models.json"))
}

pub fn load_cache() -> Result<ModelCache> {
    let Some(path) = cache_path() else {
        return Ok(ModelCache::default());
    };
    if !path.is_file() {
        return Ok(ModelCache::default());
    }
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("reading model cache {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("parsing model cache {}", path.display()))
}

pub fn save_cache(cache: &ModelCache) -> Result<()> {
    let Some(path) = cache_path() else {
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating cache directory {}", parent.display()))?;
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec_pretty(cache)?)
        .with_context(|| format!("writing model cache {}", tmp.display()))?;
    std::fs::rename(&tmp, &path)
        .with_context(|| format!("replacing model cache {}", path.display()))?;
    Ok(())
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn parse_discovered(provider: &str, value: &serde_json::Value) -> Result<Vec<CachedModel>> {
    let items = value
        .get("data")
        .and_then(serde_json::Value::as_array)
        .or_else(|| value.get("models").and_then(serde_json::Value::as_array))
        .or_else(|| value.as_array())
        .context("model endpoint did not return a model list")?;
    let mut models = Vec::new();
    for item in items {
        let Some(id) = item
            .get("id")
            .or_else(|| item.get("name"))
            .and_then(serde_json::Value::as_str)
        else {
            continue;
        };
        let name = item
            .get("name")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string);
        let context_window = [
            "context_window",
            "context_length",
            "maximum_context_length",
            "max_context_length",
        ]
        .iter()
        .find_map(|key| item.get(*key).and_then(serde_json::Value::as_u64))
        .or_else(|| {
            item.get("top_provider")
                .and_then(|p| p.get("context_length"))
                .and_then(serde_json::Value::as_u64)
        });
        let max_output_tokens = [
            "max_output_tokens",
            "max_completion_tokens",
            "max_tokens",
            "output_token_limit",
        ]
        .iter()
        .find_map(|key| item.get(*key).and_then(serde_json::Value::as_u64))
        .or_else(|| {
            item.get("top_provider")
                .and_then(|p| p.get("max_completion_tokens"))
                .and_then(serde_json::Value::as_u64)
        });
        let parameters = item
            .get("supported_parameters")
            .and_then(serde_json::Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let reasoning = item
            .get("reasoning")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
            || parameters.iter().any(|p| {
                p == "reasoning"
                    || p == "reasoning_effort"
                    || p == "include_reasoning"
                    || p == "thinking"
            });
        let thinking_levels = if reasoning {
            let mut levels = vec![
                "off".to_string(),
                "low".into(),
                "medium".into(),
                "high".into(),
            ];
            if parameters.iter().any(|p| p == "reasoning_effort")
                || item
                    .get("reasoning")
                    .and_then(|r| r.get("efforts"))
                    .is_some()
            {
                levels.push("minimal".into());
                levels.push("xhigh".into());
                levels.push("max".into());
            }
            levels
        } else {
            Vec::new()
        };
        let input = item
            .get("architecture")
            .and_then(|a| a.get("input_modalities"))
            .and_then(serde_json::Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            });
        let cost = item.get("pricing").and_then(|p| {
            let input = p
                .get("prompt")
                .and_then(serde_json::Value::as_str)
                .and_then(|v| v.parse::<f64>().ok())
                .map(|v| v * 1_000_000.0)
                .unwrap_or(0.0);
            let output = p
                .get("completion")
                .and_then(serde_json::Value::as_str)
                .and_then(|v| v.parse::<f64>().ok())
                .map(|v| v * 1_000_000.0)
                .unwrap_or(0.0);
            (input > 0.0 || output > 0.0).then_some(ModelCost { input, output })
        });
        models.push(CachedModel {
            id: id.to_string(),
            name,
            context_window,
            max_output_tokens,
            reasoning,
            thinking_levels,
            input,
            cost,
        });
    }
    if models.is_empty() {
        bail!("model endpoint for '{provider}' returned no models");
    }
    models.sort_by(|a, b| a.id.cmp(&b.id));
    models.dedup_by(|a, b| a.id == b.id);
    Ok(models)
}

pub fn update_cache(provider: &str, models: Vec<CachedModel>, merge: bool) -> Result<ModelCache> {
    let mut cache = load_cache().unwrap_or_default();
    cache.version = cache_version();
    cache.fetched_at = now_unix();
    if merge {
        let entry = cache.providers.entry(provider.to_string()).or_default();
        let mut by_id = entry
            .drain(..)
            .map(|model| (model.id.clone(), model))
            .collect::<BTreeMap<_, _>>();
        for model in models {
            by_id.insert(model.id.clone(), model);
        }
        *entry = by_id.into_values().collect();
    } else {
        cache.providers.insert(provider.to_string(), models);
    }
    save_cache(&cache)?;
    Ok(cache)
}

pub fn provider_catalog() -> Vec<BuiltinProvider> {
    [
        "openai",
        "openrouter",
        "opencode-go",
        "deepseek",
        "mistral",
        "local",
    ]
    .iter()
    .filter_map(|id| builtin_provider(id))
    .collect()
}

pub async fn discover(provider_id: &str, provider: &ProviderConfig) -> Result<Vec<CachedModel>> {
    let first_url = provider
        .resolved_models_url()
        .with_context(|| format!("provider '{provider_id}' has no model discovery URL"))?;
    let auth = auth::resolve(provider, provider_id)
        .await
        .with_context(|| format!("resolving credentials for '{provider_id}'"))?;
    let client = reqwest::Client::new();
    let mut all = Vec::new();
    let mut next = Some(first_url);
    let mut visited = std::collections::HashSet::new();
    while let Some(url) = next.take() {
        if !visited.insert(url.clone()) {
            break;
        }
        let mut builder = client.get(&url).header("accept", "application/json");
        let mut has_authorization = false;
        for (name, value) in &auth.headers {
            if name.eq_ignore_ascii_case("authorization") {
                has_authorization = true;
            }
            builder = builder.header(name, value);
        }
        if !has_authorization {
            if let Some(key) = &auth.bearer {
                builder = builder.header("authorization", format!("Bearer {key}"));
            }
        }
        let response = builder
            .send()
            .await
            .with_context(|| format!("requesting model list from {url}"))?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            bail!(
                "model discovery for '{provider_id}' failed: HTTP {}: {}",
                status.as_u16(),
                text.chars().take(1000).collect::<String>()
            );
        }
        let value: serde_json::Value = serde_json::from_str(&text)
            .with_context(|| format!("parsing model list from {url}"))?;
        all.extend(parse_discovered(provider_id, &value)?);
        next = next_page_url(&url, &value);
    }
    all.sort_by(|a, b| a.id.cmp(&b.id));
    all.dedup_by(|a, b| a.id == b.id);
    if all.is_empty() {
        bail!("model endpoint for '{provider_id}' returned no models");
    }
    Ok(all)
}

fn next_page_url(current: &str, value: &serde_json::Value) -> Option<String> {
    if let Some(next_url) = value
        .get("next")
        .or_else(|| value.get("next_url"))
        .and_then(serde_json::Value::as_str)
    {
        if next_url.starts_with("http://") || next_url.starts_with("https://") {
            return Some(next_url.to_string());
        }
        let base = url::Url::parse(current).ok()?;
        return base.join(next_url).ok().map(|url| url.to_string());
    }
    let has_more = value
        .get("has_more")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let last_id = value
        .get("last_id")
        .or_else(|| value.get("lastId"))
        .and_then(serde_json::Value::as_str)?;
    if !has_more {
        return None;
    }
    let mut url = url::Url::parse(current).ok()?;
    url.query_pairs_mut().append_pair("after", last_id);
    Some(url.to_string())
}

pub async fn refresh_provider(provider_id: &str, provider: &ProviderConfig) -> Result<usize> {
    let models = discover(provider_id, provider).await?;
    let count = models.len();
    update_cache(provider_id, models, false)?;
    Ok(count)
}
