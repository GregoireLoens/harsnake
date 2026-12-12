use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

pub const THINKING_LEVELS: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub default_model: String,
    #[serde(default)]
    pub default_provider: Option<String>,
    #[serde(default = "default_thinking")]
    pub default_thinking: String,
    /// 0 means unlimited (Pi standard).
    #[serde(default)]
    pub max_turn_requests: usize,
    #[serde(default)]
    pub providers: BTreeMap<String, ProviderConfig>,
    #[serde(default)]
    pub models: Vec<ModelConfig>,
    #[serde(default)]
    pub agents: BTreeMap<String, AgentProfileConfig>,
    #[serde(default)]
    pub compaction: CompactionConfig,
    #[serde(default)]
    pub skills: SkillsConfig,
    #[serde(default)]
    pub mcp: BTreeMap<String, McpConfig>,
    /// Legacy ids and short aliases mapped to canonical provider/model ids.
    #[serde(skip)]
    pub aliases: BTreeMap<String, String>,
}

fn default_thinking() -> String {
    "off".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProviderConfig {
    #[serde(default)]
    pub name: Option<String>,
    /// 1.1 compatibility. New configurations should use `api`.
    #[serde(default)]
    pub kind: Option<ProviderKind>,
    #[serde(default)]
    pub api: Option<ApiKind>,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub auth: Option<AuthMode>,
    #[serde(default, alias = "apiKey")]
    pub api_key: Option<String>,
    /// Runtime-only API key override (`run --api-key`); never serialized.
    #[serde(skip)]
    pub runtime_api_key: Option<String>,
    #[serde(default, alias = "auth_env")]
    pub api_key_env: Option<String>,
    #[serde(default)]
    pub api_key_command: Option<String>,
    /// Optional extra headers whose values are read from environment variables.
    #[serde(default)]
    pub headers_env: BTreeMap<String, String>,
    /// Literal headers, `$ENV` references or `!command` values.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default = "default_model_source")]
    pub models: ModelSource,
    #[serde(default)]
    pub models_url: Option<String>,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub oauth: Option<OAuthConfig>,
    #[serde(default)]
    pub compat: CompatConfig,
}

fn default_model_source() -> ModelSource {
    ModelSource::Dynamic
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Openai,
    Anthropic,
    Mock,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ApiKind {
    OpenaiCompletions,
    OpenaiResponses,
    AnthropicMessages,
    GoogleGenerativeAi,
    Mock,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    ApiKey,
    None,
    Command,
    Headers,
    OAuth,
}

impl ApiKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenaiCompletions => "openai-completions",
            Self::OpenaiResponses => "openai-responses",
            Self::AnthropicMessages => "anthropic-messages",
            Self::GoogleGenerativeAi => "google-generative-ai",
            Self::Mock => "mock",
        }
    }
}

impl AuthMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ApiKey => "api_key",
            Self::None => "none",
            Self::Command => "command",
            Self::Headers => "headers",
            Self::OAuth => "oauth",
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ModelSource {
    Dynamic,
    Builtin,
    #[default]
    Explicit,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct OAuthConfig {
    #[serde(default)]
    pub authorization_url: String,
    #[serde(default)]
    pub token_url: String,
    #[serde(default)]
    pub device_authorization_url: Option<String>,
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub audience: Option<String>,
    #[serde(default)]
    pub redirect_uri: Option<String>,
    #[serde(default)]
    pub extra_auth_params: BTreeMap<String, String>,
    /// "client_secret_post" or "none".
    #[serde(default)]
    pub token_auth_method: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CompatConfig {
    #[serde(default)]
    pub thinking_format: Option<ThinkingFormat>,
    #[serde(default)]
    pub supports_store: bool,
}

impl ProviderConfig {
    pub fn effective_api(&self) -> ApiKind {
        if let Some(api) = self.api {
            return api;
        }
        match self.kind {
            Some(ProviderKind::Anthropic) => ApiKind::AnthropicMessages,
            Some(ProviderKind::Mock) => ApiKind::Mock,
            Some(ProviderKind::Openai) | None => ApiKind::OpenaiCompletions,
        }
    }

    pub fn effective_auth(&self) -> AuthMode {
        if let Some(auth) = self.auth {
            return auth;
        }
        if self.effective_api() == ApiKind::Mock {
            return AuthMode::None;
        }
        if self.base_url.starts_with("http://127.0.0.1")
            || self.base_url.starts_with("http://localhost")
        {
            return AuthMode::None;
        }
        AuthMode::ApiKey
    }

    pub fn display_name(&self) -> &str {
        self.name.as_deref().unwrap_or("")
    }

    pub fn resolved_models_url(&self) -> Option<String> {
        if let Some(url) = &self.models_url {
            return Some(url.clone());
        }
        if self.base_url.is_empty() {
            return None;
        }
        let base = self.base_url.trim_end_matches('/');
        Some(if base.ends_with("/v1") {
            format!("{base}/models")
        } else {
            format!("{base}/v1/models")
        })
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ThinkingFormat {
    #[default]
    Auto,
    OpenaiEffort,
    OpenaiResponses,
    OpenaiReasoningObject,
    AnthropicAdaptive,
    AnthropicBudget,
    GoogleLevel,
    GoogleBudget,
    EnableThinking,
    ChatTemplateKwargs,
    ThinkingBudget,
    ThinkingType,
    None,
}

#[derive(Debug, Clone)]
pub struct ThinkingConfig {
    pub levels: Vec<String>,
    pub default: Option<String>,
    pub provider_values: BTreeMap<String, String>,
    pub budgets: BTreeMap<String, u64>,
    pub visible: bool,
    pub format: ThinkingFormat,
    pub always_thinking: bool,
}

impl Default for ThinkingConfig {
    fn default() -> Self {
        Self {
            levels: vec!["off".into()],
            default: None,
            provider_values: BTreeMap::new(),
            budgets: BTreeMap::new(),
            visible: true,
            format: ThinkingFormat::Auto,
            always_thinking: false,
        }
    }
}

#[derive(Deserialize, Default)]
struct ThinkingTable {
    #[serde(default)]
    levels: Option<Vec<String>>,
    #[serde(default)]
    default: Option<String>,
    #[serde(default)]
    provider_values: BTreeMap<String, String>,
    #[serde(default)]
    budgets: BTreeMap<String, u64>,
    #[serde(default)]
    visible: Option<bool>,
    #[serde(default)]
    format: Option<ThinkingFormat>,
    #[serde(default)]
    always_thinking: Option<bool>,
}

impl<'de> Deserialize<'de> for ThinkingConfig {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Levels(Vec<String>),
            Full(ThinkingTable),
        }
        let repr = Repr::deserialize(deserializer)?;
        let mut cfg = ThinkingConfig::default();
        match repr {
            Repr::Levels(levels) => cfg.levels = levels,
            Repr::Full(table) => {
                if let Some(levels) = table.levels {
                    cfg.levels = levels;
                }
                cfg.default = table.default;
                cfg.provider_values = table.provider_values;
                cfg.budgets = table.budgets;
                cfg.visible = table.visible.unwrap_or(true);
                cfg.format = table.format.unwrap_or_default();
                cfg.always_thinking = table.always_thinking.unwrap_or(false);
            }
        }
        Ok(cfg)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelConfig {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub context_window: u64,
    #[serde(default)]
    pub max_output_tokens: u64,
    #[serde(default)]
    pub thinking: ThinkingConfig,
    #[serde(default)]
    pub default_thinking: Option<String>,
    /// 1.1 compatibility; merged into `thinking.budgets`.
    #[serde(default)]
    pub thinking_budgets: BTreeMap<String, u64>,
    #[serde(default)]
    pub reasoning: bool,
    #[serde(default)]
    pub input: Option<Vec<String>>,
    #[serde(default)]
    pub cost: Option<ModelCost>,
    #[serde(default)]
    pub api: Option<ApiKind>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(skip)]
    pub source: ModelSource,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ModelCost {
    #[serde(default)]
    pub input: f64,
    #[serde(default)]
    pub output: f64,
}

impl ModelConfig {
    pub fn key(&self) -> String {
        if self.provider.is_empty() || self.model.is_empty() {
            self.id.clone()
        } else {
            format!("{}/{}", self.provider, self.model)
        }
    }

    pub fn display_name(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.model)
    }

    pub fn supports_thinking(&self, level: &str) -> bool {
        self.thinking.levels.iter().any(|l| l == level)
    }

    pub fn effective_default_thinking(&self, cfg_default: &str) -> String {
        if let Some(v) = &self.thinking.default {
            return v.clone();
        }
        if let Some(v) = &self.default_thinking {
            if self.supports_thinking(v) {
                return v.clone();
            }
        }
        if self.supports_thinking(cfg_default) {
            return cfg_default.to_string();
        }
        self.thinking
            .levels
            .first()
            .cloned()
            .unwrap_or_else(|| "off".into())
    }

    pub fn provider_value(&self, level: &str) -> Option<String> {
        if level == "off" {
            return None;
        }
        if let Some(value) = self.thinking.provider_values.get(level) {
            return Some(value.clone());
        }
        match self.effective_format() {
            ThinkingFormat::OpenaiEffort
            | ThinkingFormat::OpenaiResponses
            | ThinkingFormat::OpenaiReasoningObject
            | ThinkingFormat::GoogleLevel
            | ThinkingFormat::AnthropicAdaptive => {
                if matches!(level, "xhigh" | "max") {
                    None
                } else {
                    Some(level.to_string())
                }
            }
            _ => None,
        }
    }

    pub fn effective_format(&self) -> ThinkingFormat {
        if self.thinking.format != ThinkingFormat::Auto {
            return self.thinking.format;
        }
        match self.api {
            Some(ApiKind::OpenaiResponses) => ThinkingFormat::OpenaiResponses,
            Some(ApiKind::AnthropicMessages) => ThinkingFormat::AnthropicBudget,
            Some(ApiKind::GoogleGenerativeAi) => ThinkingFormat::GoogleLevel,
            _ => ThinkingFormat::OpenaiEffort,
        }
    }

    pub fn thinking_budget(&self, level: &str) -> Option<u64> {
        if level == "off" {
            return None;
        }
        let default = match level {
            "minimal" => 1024,
            "low" => 2048,
            "medium" => 8192,
            "high" => 16384,
            "xhigh" => 32768,
            "max" => 65536,
            _ => return None,
        };
        let budget = *self.thinking.budgets.get(level).unwrap_or(&default);
        Some(budget.min(self.max_output_tokens.saturating_sub(1)).max(1))
    }

    pub fn normalized(mut self) -> Self {
        if self.provider.is_empty() {
            if let Some((provider, rest)) = self.id.split_once('/') {
                self.provider = provider.to_string();
                if self.model.is_empty() {
                    self.model = rest.to_string();
                }
            }
        }
        if self.model.is_empty() {
            self.model = self
                .id
                .split_once('/')
                .map(|(_, m)| m.to_string())
                .unwrap_or_else(|| self.id.clone());
        }
        if self.context_window == 0 {
            self.context_window = 128_000;
        }
        if self.max_output_tokens == 0 {
            self.max_output_tokens = 8_192;
        }
        if self.thinking.levels.is_empty() {
            self.thinking.levels = vec!["off".into()];
        }
        let mut seen = HashSet::new();
        self.thinking.levels.retain(|level| {
            THINKING_LEVELS.contains(&level.as_str()) && seen.insert(level.clone())
        });
        if self.thinking.levels.is_empty() {
            self.thinking.levels = vec!["off".into()];
        }
        self.thinking.levels.sort_by_key(|level| {
            THINKING_LEVELS
                .iter()
                .position(|l| l == level)
                .unwrap_or(99)
        });
        if self.thinking.budgets.is_empty() {
            self.thinking.budgets = std::mem::take(&mut self.thinking_budgets);
        } else {
            for (level, budget) in std::mem::take(&mut self.thinking_budgets) {
                self.thinking.budgets.entry(level).or_insert(budget);
            }
        }
        if !self.thinking.budgets.is_empty() {
            self.reasoning = true;
        }
        if self.thinking.levels.iter().any(|l| l != "off") {
            self.reasoning = true;
        }
        if self.thinking.always_thinking && !self.thinking.levels.is_empty() {
            self.thinking.levels.retain(|l| l != "off");
            if self.thinking.levels.is_empty() {
                self.thinking.levels = vec!["minimal".into()];
            }
            self.thinking.visible = true;
        }
        if self.reasoning && !self.thinking.levels.contains(&"off".to_string()) {
            self.thinking.always_thinking = true;
        }
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AgentProfileConfig {
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub tools: Option<Vec<String>>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub thinking: Option<String>,
    #[serde(default)]
    pub max_turn_requests: Option<usize>,
    #[serde(default)]
    pub max_duration_secs: Option<u64>,
    #[serde(default)]
    pub allow_subagents: Option<bool>,
    #[serde(default)]
    pub read_only: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct AgentProfile {
    pub name: String,
    pub description: String,
    pub tools: Option<Vec<String>>,
    pub model: Option<String>,
    pub thinking: Option<String>,
    pub max_turn_requests: Option<usize>,
    pub max_duration_secs: u64,
    pub allow_subagents: bool,
    pub read_only: bool,
}

impl AgentProfile {
    pub fn allows_tool(&self, name: &str) -> bool {
        let Some(tools) = &self.tools else {
            return !self.read_only || is_read_only_tool(name);
        };
        tools.iter().any(|tool| {
            tool == name
                || tool == "mcp__*" && name.starts_with("mcp__")
                || tool.ends_with('*') && name.starts_with(tool.trim_end_matches('*'))
        })
    }
}

fn is_read_only_tool(name: &str) -> bool {
    matches!(name, "read_file" | "glob" | "grep" | "skill")
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompactionConfig {
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "default_reserve_tokens")]
    pub reserve_tokens: u64,
    #[serde(default = "default_keep_recent_tokens")]
    pub keep_recent_tokens: u64,
    #[serde(default = "default_max_compactions")]
    pub max_per_turn: usize,
    #[serde(default = "default_thinking")]
    pub thinking: String,
    #[serde(default)]
    pub models: BTreeMap<String, CompactionModelConfig>,
}

impl Default for CompactionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            reserve_tokens: default_reserve_tokens(),
            keep_recent_tokens: default_keep_recent_tokens(),
            max_per_turn: default_max_compactions(),
            thinking: default_thinking(),
            models: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompactionModelConfig {
    pub reserve_tokens: Option<u64>,
    pub keep_recent_tokens: Option<u64>,
}

fn yes() -> bool {
    true
}
fn default_reserve_tokens() -> u64 {
    16_384
}
fn default_keep_recent_tokens() -> u64 {
    20_000
}
fn default_max_compactions() -> usize {
    8
}

impl CompactionConfig {
    pub fn for_model(&self, model_id: &str) -> (u64, u64) {
        let over = self.models.get(model_id).or_else(|| {
            model_id
                .split_once('/')
                .and_then(|(_, model)| self.models.get(model))
        });
        (
            over.and_then(|m| m.reserve_tokens)
                .unwrap_or(self.reserve_tokens),
            over.and_then(|m| m.keep_recent_tokens)
                .unwrap_or(self.keep_recent_tokens),
        )
    }

    pub fn fit_for_context(&self, model_id: &str, context_window: u64) -> (u64, u64) {
        let (reserve, keep) = self.for_model(model_id);
        if reserve + keep < context_window {
            return (reserve, keep);
        }
        let quarter = (context_window / 4).max(1);
        (quarter, quarter)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SkillsConfig {
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "default_max_skills")]
    pub max_skills: usize,
    #[serde(default = "default_metadata_tokens")]
    pub max_metadata_tokens: u64,
    #[serde(default)]
    pub allow_write: bool,
    #[serde(default)]
    pub paths: Vec<String>,
}

impl Default for SkillsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_skills: default_max_skills(),
            max_metadata_tokens: default_metadata_tokens(),
            allow_write: false,
            paths: Vec::new(),
        }
    }
}

fn default_max_skills() -> usize {
    100
}
fn default_metadata_tokens() -> u64 {
    4_000
}

#[derive(Debug, Clone, Deserialize)]
pub struct McpConfig {
    pub transport: McpTransport,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub headers_env: BTreeMap<String, String>,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub call_timeout_ms: Option<u64>,
    #[serde(default)]
    pub connect_timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum McpTransport {
    Stdio,
    Http,
    Sse,
}

impl Config {
    pub fn load(cwd: &Path) -> Result<Self> {
        let paths = config_paths(cwd)?;
        let mut merged: Option<toml::Value> = None;
        for path in &paths {
            if path.is_file() {
                let text = std::fs::read_to_string(path)
                    .with_context(|| format!("reading config {}", path.display()))?;
                let value: toml::Value = toml::from_str(&text)
                    .with_context(|| format!("parsing config {}", path.display()))?;
                merged = Some(match merged {
                    Some(base) => merge_toml(base, value),
                    None => value,
                });
            }
        }
        let value = merged.ok_or_else(|| {
            anyhow::anyhow!(
                "no configuration found; create ./harsnake.toml or ~/.config/harsnake/config.toml"
            )
        })?;
        let mut cfg: Config = value.try_into().context("invalid configuration")?;
        cfg.apply_provider_defaults();
        cfg.load_models()?;
        cfg.normalize();
        cfg.validate()?;
        Ok(cfg)
    }

    fn apply_provider_defaults(&mut self) {
        for (id, provider) in &mut self.providers {
            if let Some(builtin) = crate::catalog::builtin_provider(id) {
                if provider.base_url.is_empty() {
                    provider.base_url = builtin.base_url.to_string();
                }
                if provider.api.is_none() && provider.kind.is_none() {
                    provider.api = Some(builtin.api);
                }
                if provider.name.is_none() {
                    provider.name = Some(builtin.name.to_string());
                }
                if provider.api_key_env.is_none() {
                    provider.api_key_env = builtin.api_key_env.clone();
                }
                if provider.models_url.is_none() {
                    provider.models_url = builtin.models_url.clone();
                }
                if provider.oauth.is_none() {
                    provider.oauth = builtin.oauth.clone();
                }
                if id == "openrouter" && provider.compat.thinking_format.is_none() {
                    provider.compat.thinking_format =
                        Some(crate::config::ThinkingFormat::OpenaiReasoningObject);
                }
            }
        }
    }

    fn load_models(&mut self) -> Result<()> {
        let explicit = std::mem::take(&mut self.models);
        let cache = crate::catalog::load_cache().unwrap_or_default();
        let mut merged: BTreeMap<String, ModelConfig> = BTreeMap::new();

        for (provider_id, provider) in &self.providers {
            if !provider.enabled || provider.models == ModelSource::Explicit {
                continue;
            }
            if provider.models != ModelSource::Builtin {
                if let Some(models) = cache.providers.get(provider_id) {
                    for cached in models {
                        let model = cached.to_model(provider_id);
                        merged.insert(model.key(), model);
                    }
                }
            }
            for model in crate::catalog::builtin_models(provider_id) {
                merged.entry(model.key()).or_insert(model);
            }
        }

        for model in explicit {
            let model = model.normalized();
            let key = model.key();
            match merged.get(&key).cloned() {
                Some(base) => merged.insert(key, merge_model(base, model)),
                None => merged.insert(key, model),
            };
        }

        for model in merged.values_mut() {
            *model = model.clone().normalized();
        }
        self.models = merged.into_values().collect();
        Ok(())
    }

    fn normalize(&mut self) {
        self.aliases.clear();
        let mut short_counts: HashMap<String, usize> = HashMap::new();
        for model in &self.models {
            *short_counts.entry(model.model.clone()).or_default() += 1;
        }
        for model in &mut self.models {
            let original = model.id.clone();
            let canonical = model.key();
            if !original.is_empty() && original != canonical {
                self.aliases.insert(original, canonical.clone());
            }
            if short_counts.get(&model.model).copied().unwrap_or(0) == 1 {
                self.aliases
                    .entry(model.model.clone())
                    .or_insert(canonical.clone());
            }
            model.id = canonical;
        }

        if !self.default_model.is_empty() {
            let mut requested = self.default_model.clone();
            if !requested.contains('/') {
                if let Some(provider) = &self.default_provider {
                    let candidate = format!("{provider}/{requested}");
                    if self.models.iter().any(|model| model.id == candidate) {
                        requested = candidate;
                    }
                }
            }
            if let Some(canonical) = self.resolve_alias(&requested) {
                self.default_model = canonical;
            }
        } else {
            let candidate = self
                .default_provider
                .as_ref()
                .and_then(|provider| {
                    self.models
                        .iter()
                        .find(|model| &model.provider == provider)
                        .map(|model| model.id.clone())
                })
                .or_else(|| self.models.first().map(|model| model.id.clone()));
            if let Some(model) = candidate {
                self.default_model = model;
            }
        }

        for model in &mut self.models {
            if model.api.is_none() {
                model.api = self
                    .providers
                    .get(&model.provider)
                    .map(|provider| provider.effective_api());
            }
            if model.thinking.format == ThinkingFormat::Auto {
                if let Some(provider) = self.providers.get(&model.provider) {
                    if let Some(format) = provider.compat.thinking_format {
                        model.thinking.format = format;
                    }
                }
            }
            if let Some(default) = model.thinking.default.clone() {
                if !model.supports_thinking(&default) {
                    model.thinking.default = None;
                }
            }
            for level in model.thinking.budgets.keys() {
                if !model.supports_thinking(level) {
                    // Keep the value for diagnostics but do not use it.
                }
            }
            if model.thinking.default.is_none() {
                let level = model.effective_default_thinking(&self.default_thinking);
                model.thinking.default = Some(level);
            }
        }
    }

    fn resolve_alias(&self, id: &str) -> Option<String> {
        if self.models.iter().any(|model| model.id == id) {
            return Some(id.to_string());
        }
        if let Some(canonical) = self.aliases.get(id) {
            return Some(canonical.clone());
        }
        if let Some((provider, model)) = id.split_once('/') {
            let key = format!("{provider}/{model}");
            if self.models.iter().any(|m| m.id == key) {
                return Some(key);
            }
        }
        let matches = self
            .models
            .iter()
            .filter(|m| m.model == id || m.display_name() == id)
            .collect::<Vec<_>>();
        (matches.len() == 1).then(|| matches[0].id.clone())
    }

    pub fn validate(&self) -> Result<()> {
        for (id, provider) in &self.providers {
            if provider.base_url.trim().is_empty() && provider.effective_api() != ApiKind::Mock {
                bail!("provider '{id}' has an empty base_url");
            }
            if provider.effective_auth() == AuthMode::OAuth && provider.oauth.is_none() {
                bail!("provider '{id}' uses OAuth but has no [providers.{id}.oauth] configuration");
            }
            if let Some(oauth) = &provider.oauth {
                if oauth.authorization_url.is_empty()
                    && oauth.device_authorization_url.is_none()
                    && oauth.token_url.is_empty()
                {
                    bail!("provider '{id}' has incomplete OAuth configuration");
                }
            }
        }
        let mut ids = HashSet::new();
        for model in &self.models {
            if !ids.insert(model.id.clone()) {
                bail!("duplicate model id '{}'", model.id);
            }
            let provider = self.providers.get(&model.provider).with_context(|| {
                format!(
                    "model '{}' references unknown provider '{}'",
                    model.id, model.provider
                )
            })?;
            if provider.base_url.trim().is_empty() && provider.effective_api() != ApiKind::Mock {
                bail!(
                    "model '{}' provider '{}' has an empty base_url",
                    model.id,
                    model.provider
                );
            }
            if model.context_window == 0 || model.max_output_tokens == 0 {
                bail!("model '{}' has invalid context/output limits", model.id);
            }
            if model.thinking.levels.is_empty() {
                bail!("model '{}' has no thinking levels", model.id);
            }
            for level in &model.thinking.levels {
                if !THINKING_LEVELS.contains(&level.as_str()) {
                    bail!(
                        "model '{}' has invalid thinking level '{}'",
                        model.id,
                        level
                    );
                }
            }
            if model.thinking.always_thinking && model.thinking.levels.iter().any(|l| l == "off") {
                bail!("model '{}' is always-thinking but exposes 'off'", model.id);
            }
            let default = model
                .thinking
                .default
                .as_deref()
                .or(model.default_thinking.as_deref());
            if let Some(default) = default {
                if !model.supports_thinking(default) {
                    bail!(
                        "model '{}' default_thinking '{}' is not in its thinking list",
                        model.id,
                        default
                    );
                }
            }
            for (level, budget) in &model.thinking.budgets {
                if !model.supports_thinking(level) {
                    bail!(
                        "model '{}' has a thinking budget for unsupported level '{}'",
                        model.id,
                        level
                    );
                }
                if *budget >= model.max_output_tokens {
                    bail!(
                        "model '{}' thinking budget '{}' must be < max_output_tokens",
                        model.id,
                        level
                    );
                }
            }
            let (reserve, keep) = self.compaction.for_model(&model.id);
            if self.compaction.enabled
                && model.source == ModelSource::Explicit
                && reserve + keep >= model.context_window
            {
                bail!(
                    "model '{}' compaction reserve+keep ({} + {}) must be < context_window {}",
                    model.id,
                    reserve,
                    keep,
                    model.context_window
                );
            }
        }
        if !self.default_model.is_empty() && self.model(&self.default_model).is_none() {
            bail!("default_model '{}' does not exist", self.default_model);
        }
        if !THINKING_LEVELS.contains(&self.default_thinking.as_str()) {
            bail!("default_thinking '{}' is invalid", self.default_thinking);
        }
        if !THINKING_LEVELS.contains(&self.compaction.thinking.as_str()) {
            bail!(
                "compaction.thinking '{}' is invalid",
                self.compaction.thinking
            );
        }
        if self.skills.max_skills == 0 || self.skills.max_metadata_tokens == 0 {
            bail!("skills.max_skills and skills.max_metadata_tokens must be > 0");
        }
        for (name, profile) in self.agent_profiles() {
            if let Some(model) = &profile.model {
                if self.model(model).is_none() {
                    bail!("agent '{name}' references unknown model '{model}'");
                }
            }
            if let Some(thinking) = &profile.thinking {
                if !THINKING_LEVELS.contains(&thinking.as_str()) {
                    bail!("agent '{name}' has invalid thinking level '{thinking}'");
                }
            }
        }
        for (name, server) in &self.mcp {
            if server.transport == McpTransport::Sse {
                bail!("MCP server '{}' uses unsupported transport 'sse'", name);
            }
            if server.transport == McpTransport::Stdio
                && server.command.as_deref().unwrap_or("").is_empty()
            {
                bail!("MCP server '{}' requires a command for stdio", name);
            }
            if server.transport == McpTransport::Http
                && server.url.as_deref().unwrap_or("").is_empty()
            {
                bail!("MCP server '{}' requires a URL for http", name);
            }
        }
        Ok(())
    }

    pub fn model(&self, id: &str) -> Option<&ModelConfig> {
        if let Some(model) = self.models.iter().find(|m| m.id == id) {
            return Some(model);
        }
        if let Some(canonical) = self.aliases.get(id) {
            return self.models.iter().find(|m| &m.id == canonical);
        }
        let matches = self
            .models
            .iter()
            .filter(|m| m.model == id || m.display_name() == id)
            .collect::<Vec<_>>();
        (matches.len() == 1).then(|| matches[0])
    }

    pub fn resolved_default_model(&self) -> Result<&ModelConfig> {
        let id = if self.default_model.is_empty() {
            self.models.first().map(|m| m.id.as_str()).unwrap_or("")
        } else {
            self.default_model.as_str()
        };
        self.model(id)
            .with_context(|| format!("default model '{id}' does not exist"))
    }

    pub fn provider(&self, model: &ModelConfig) -> Result<&ProviderConfig> {
        self.providers
            .get(&model.provider)
            .with_context(|| format!("provider '{}' does not exist", model.provider))
    }

    pub fn provider_for(&self, id: &str) -> Option<(&String, &ProviderConfig)> {
        self.providers.get_key_value(id)
    }

    pub fn model_provider(&self, model: &ModelConfig) -> Result<&ProviderConfig> {
        self.provider(model)
    }

    pub fn models_for_provider(&self, provider: &str) -> Vec<&ModelConfig> {
        self.models
            .iter()
            .filter(|model| model.provider == provider)
            .collect()
    }

    pub fn agent_profiles(&self) -> BTreeMap<String, AgentProfile> {
        let mut profiles = builtin_profiles();
        for (name, over) in &self.agents {
            let profile = profiles
                .entry(name.clone())
                .or_insert_with(|| AgentProfile {
                    name: name.clone(),
                    description: format!("{name} agent"),
                    tools: None,
                    model: None,
                    thinking: None,
                    max_turn_requests: None,
                    max_duration_secs: 900,
                    allow_subagents: true,
                    read_only: false,
                });
            if let Some(description) = &over.description {
                profile.description = description.clone();
            }
            if let Some(tools) = &over.tools {
                profile.tools = Some(tools.clone());
            }
            if over.model.is_some() {
                profile.model = over.model.clone();
            }
            if over.thinking.is_some() {
                profile.thinking = over.thinking.clone();
            }
            if over.max_turn_requests.is_some() {
                profile.max_turn_requests = over.max_turn_requests;
            }
            if let Some(duration) = over.max_duration_secs {
                profile.max_duration_secs = duration;
            }
            if let Some(allow) = over.allow_subagents {
                profile.allow_subagents = allow;
            }
            if let Some(read_only) = over.read_only {
                profile.read_only = read_only;
            }
        }
        profiles
    }

    pub fn agent_profile(&self, name: &str) -> Result<AgentProfile> {
        self.agent_profiles()
            .get(name)
            .cloned()
            .with_context(|| format!("unknown agent profile '{name}'"))
    }

    pub fn api_key(&self, provider: &ProviderConfig) -> Option<String> {
        provider
            .api_key
            .clone()
            .or_else(|| {
                provider
                    .api_key_env
                    .as_ref()
                    .and_then(|name| std::env::var(name).ok())
            })
            .filter(|v| !v.is_empty())
    }
}

fn builtin_profiles() -> BTreeMap<String, AgentProfile> {
    let mut profiles = BTreeMap::new();
    profiles.insert(
        "general".into(),
        AgentProfile {
            name: "general".into(),
            description: "General implementation worker".into(),
            tools: None,
            model: None,
            thinking: None,
            max_turn_requests: Some(120),
            max_duration_secs: 900,
            allow_subagents: true,
            read_only: false,
        },
    );
    profiles.insert(
        "explore".into(),
        AgentProfile {
            name: "explore".into(),
            description: "Explore a codebase without writing".into(),
            tools: Some(vec!["read_file".into(), "glob".into(), "grep".into()]),
            model: None,
            thinking: Some("low".into()),
            max_turn_requests: Some(40),
            max_duration_secs: 600,
            allow_subagents: false,
            read_only: true,
        },
    );
    profiles.insert(
        "review".into(),
        AgentProfile {
            name: "review".into(),
            description: "Review code and report findings without writing".into(),
            tools: Some(vec!["read_file".into(), "glob".into(), "grep".into()]),
            model: None,
            thinking: Some("medium".into()),
            max_turn_requests: Some(60),
            max_duration_secs: 600,
            allow_subagents: false,
            read_only: true,
        },
    );
    profiles
}

fn merge_model(base: ModelConfig, over: ModelConfig) -> ModelConfig {
    let mut model = base;
    if !over.id.is_empty() {
        model.id = over.id;
    }
    model.source = ModelSource::Explicit;
    if !over.provider.is_empty() {
        model.provider = over.provider;
    }
    if !over.model.is_empty() {
        model.model = over.model;
    }
    if over.display_name.is_some() {
        model.display_name = over.display_name;
    }
    if over.context_window > 0 {
        model.context_window = over.context_window;
    }
    if over.max_output_tokens > 0 {
        model.max_output_tokens = over.max_output_tokens;
    }
    if !over.thinking.levels.is_empty() {
        model.thinking = over.thinking;
    }
    if let Some(default) = over.default_thinking {
        model.default_thinking = Some(default);
    }
    if !over.thinking_budgets.is_empty() {
        model.thinking_budgets = over.thinking_budgets;
    }
    if over.reasoning {
        model.reasoning = true;
    }
    if over.input.is_some() {
        model.input = over.input;
    }
    if over.cost.is_some() {
        model.cost = over.cost;
    }
    if over.api.is_some() {
        model.api = over.api;
    }
    if over.base_url.is_some() {
        model.base_url = over.base_url;
    }
    if !over.headers.is_empty() {
        model.headers = over.headers;
    }
    model
}

fn config_paths(cwd: &Path) -> Result<Vec<PathBuf>> {
    if let Ok(explicit) = std::env::var("HARSNAKE_CONFIG") {
        if !explicit.is_empty() {
            return Ok(vec![PathBuf::from(explicit)]);
        }
    }
    let mut paths = Vec::new();
    if let Some(config_dir) = dirs::config_dir() {
        paths.push(config_dir.join("harsnake").join("config.toml"));
    }
    paths.push(cwd.join("harsnake.toml"));
    Ok(paths)
}

fn merge_toml(base: toml::Value, overlay: toml::Value) -> toml::Value {
    match (base, overlay) {
        (toml::Value::Table(mut a), toml::Value::Table(b)) => {
            for (key, value) in b {
                let merged = match a.remove(&key) {
                    Some(existing) => merge_toml(existing, value),
                    None => value,
                };
                a.insert(key, merged);
            }
            toml::Value::Table(a)
        }
        (_, overlay) => overlay,
    }
}
