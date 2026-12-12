use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub default_model: String,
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
    pub compaction: CompactionConfig,
    #[serde(default)]
    pub skills: SkillsConfig,
    #[serde(default)]
    pub mcp: BTreeMap<String, McpConfig>,
}

fn default_thinking() -> String {
    "off".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProviderConfig {
    pub kind: ProviderKind,
    pub base_url: String,
    #[serde(default)]
    pub api_key_env: Option<String>,
    /// Optional extra headers whose values are read from environment variables.
    #[serde(default)]
    pub headers_env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Openai,
    Anthropic,
    Mock,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelConfig {
    pub id: String,
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub display_name: Option<String>,
    pub context_window: u64,
    pub max_output_tokens: u64,
    #[serde(default = "default_thinking_levels")]
    pub thinking: Vec<String>,
    #[serde(default)]
    pub default_thinking: Option<String>,
    #[serde(default)]
    pub thinking_budgets: BTreeMap<String, u64>,
}

fn default_thinking_levels() -> Vec<String> {
    vec!["off".to_string()]
}

impl ModelConfig {
    pub fn display_name(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.id)
    }

    pub fn supports_thinking(&self, level: &str) -> bool {
        self.thinking.iter().any(|l| l == level)
    }

    pub fn effective_default_thinking(&self, cfg_default: &str) -> String {
        if let Some(v) = &self.default_thinking {
            return v.clone();
        }
        if self.supports_thinking(cfg_default) {
            cfg_default.to_string()
        } else {
            self.thinking
                .first()
                .cloned()
                .unwrap_or_else(|| "off".into())
        }
    }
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
        let over = self.models.get(model_id);
        (
            over.and_then(|m| m.reserve_tokens)
                .unwrap_or(self.reserve_tokens),
            over.and_then(|m| m.keep_recent_tokens)
                .unwrap_or(self.keep_recent_tokens),
        )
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
        let cfg: Config = value.try_into().context("invalid configuration")?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<()> {
        if self.models.is_empty() {
            bail!("configuration must declare at least one [[models]] entry");
        }
        let mut ids = std::collections::HashSet::new();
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
            if provider.base_url.trim().is_empty() {
                bail!("provider '{}' has an empty base_url", model.provider);
            }
            if model.context_window == 0 || model.max_output_tokens == 0 {
                bail!("model '{}' has invalid context/output limits", model.id);
            }
            for level in &model.thinking {
                if !["off", "low", "medium", "high"].contains(&level.as_str()) {
                    bail!(
                        "model '{}' has invalid thinking level '{}'",
                        model.id,
                        level
                    );
                }
            }
            if let Some(default) = &model.default_thinking {
                if !model.supports_thinking(default) {
                    bail!(
                        "model '{}' default_thinking '{}' is not in its thinking list",
                        model.id,
                        default
                    );
                }
            }
            for level in ["low", "medium", "high"] {
                if let Some(budget) = model.thinking_budgets.get(level) {
                    if *budget >= model.max_output_tokens {
                        bail!(
                            "model '{}' thinking budget '{}' must be < max_output_tokens",
                            model.id,
                            level
                        );
                    }
                }
            }
            let (reserve, keep) = self.compaction.for_model(&model.id);
            if self.compaction.enabled && reserve + keep >= model.context_window {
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
        if !["off", "low", "medium", "high"].contains(&self.default_thinking.as_str()) {
            bail!("default_thinking '{}' is invalid", self.default_thinking);
        }
        if self.skills.max_skills == 0 || self.skills.max_metadata_tokens == 0 {
            bail!("skills.max_skills and skills.max_metadata_tokens must be > 0");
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
        self.models.iter().find(|m| m.id == id)
    }

    pub fn resolved_default_model(&self) -> Result<&ModelConfig> {
        let id = if self.default_model.is_empty() {
            self.models.first().map(|m| m.id.as_str()).unwrap_or("")
        } else {
            self.default_model.as_str()
        };
        self.model(id)
            .with_context(|| format!("default model '{}' does not exist", id))
    }

    pub fn provider(&self, model: &ModelConfig) -> Result<&ProviderConfig> {
        self.providers
            .get(&model.provider)
            .with_context(|| format!("provider '{}' does not exist", model.provider))
    }

    pub fn api_key(&self, provider: &ProviderConfig) -> Option<String> {
        provider
            .api_key_env
            .as_ref()
            .and_then(|name| std::env::var(name).ok())
            .filter(|v| !v.is_empty())
    }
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
