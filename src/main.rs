#![allow(clippy::collapsible_if)]

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use harsnake::agent::{Agent, SessionRuntime};
use harsnake::auth;
use harsnake::catalog;
use harsnake::config::{ApiKind, Config, ModelSource};
use harsnake::events::{AgentEvent, EventSink};
use harsnake::mcp::McpManager;
use harsnake::messages::StopReason;
use harsnake::skills::SkillRegistry;
use harsnake::subagent::SubagentManager;
use harsnake::tools::ToolRegistry;

#[derive(Parser)]
#[command(
    name = "harsnake",
    version,
    about = "A lightweight headless coding agent harness"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run one prompt to completion.
    Run {
        /// Prompt text. Use '-' or omit to read stdin.
        prompt: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        thinking: Option<String>,
        #[arg(long)]
        agent: Option<String>,
        #[arg(long)]
        api_key: Option<String>,
        #[arg(long)]
        cwd: Option<PathBuf>,
        #[arg(long, default_value_t = 0)]
        max_turn_requests: usize,
        #[arg(long)]
        timeout: Option<String>,
        #[arg(long, default_value = "text")]
        output: String,
        #[arg(long)]
        quiet: bool,
        #[arg(long)]
        no_instructions: bool,
        #[arg(long)]
        no_skills: bool,
        #[arg(long)]
        cancel_children: bool,
        #[arg(long = "skill")]
        skills: Vec<String>,
    },
    /// List and discover models.
    Models {
        #[arg(long)]
        provider: Option<String>,
        #[arg(long)]
        refresh: bool,
        #[arg(long)]
        json: bool,
    },
    /// Manage provider connections.
    Providers {
        #[command(subcommand)]
        action: ProviderAction,
    },
    /// Manage stored credentials.
    Auth {
        #[command(subcommand)]
        action: AuthAction,
    },
    /// List agent profiles.
    Agents {
        #[command(subcommand)]
        action: AgentAction,
    },
    /// Inspect or migrate configuration.
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// List discovered Agent Skills.
    Skills {
        #[arg(long)]
        json: bool,
    },
    /// Check for, download and install a new Harsnake release.
    SelfUpdate {
        #[arg(long)]
        check: bool,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        version: Option<String>,
        #[arg(long)]
        rollback: bool,
        #[arg(long)]
        force: bool,
    },
    /// Run an Agent Client Protocol v1 server on stdio.
    Acp,
}

#[derive(Subcommand)]
enum ProviderAction {
    /// List built-in and configured providers.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Add a provider to the user or project configuration.
    Add {
        id: String,
        #[arg(long)]
        api: Option<String>,
        #[arg(long)]
        base_url: Option<String>,
        #[arg(long)]
        auth: Option<String>,
        #[arg(long)]
        api_key_env: Option<String>,
        #[arg(long)]
        models_url: Option<String>,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        force: bool,
    },
    /// Remove a provider from the configuration.
    Remove {
        id: String,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum AuthAction {
    /// Store an API key or run an OAuth flow.
    Login {
        provider: String,
        #[arg(long, default_value = "api-key")]
        mode: String,
        #[arg(long)]
        api_key: Option<String>,
    },
    /// Show stored credential status without revealing secrets.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Remove a stored credential.
    Logout { provider: String },
}

#[derive(Subcommand)]
enum AgentAction {
    /// List built-in and configured agent profiles.
    List {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Migrate a 1.x configuration to the 1.3 provider format.
    Migrate {
        #[arg(long, default_value_t = 3)]
        to: u32,
    },
}

fn main() {
    let cli = Cli::parse();
    init_logging();
    let code = match cli.command {
        Command::Models {
            provider,
            refresh,
            json,
        } => match block_on(models_command(provider, refresh, json)) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("harsnake: {e:#}");
                3
            }
        },
        Command::Providers { action } => match providers_command(action) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("harsnake: {e:#}");
                3
            }
        },
        Command::Auth { action } => match auth_command(action) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("harsnake: {e:#}");
                3
            }
        },
        Command::Agents { action } => match agents_command(action) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("harsnake: {e:#}");
                3
            }
        },
        Command::Config { action } => match config_command(action) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("harsnake: {e:#}");
                3
            }
        },
        Command::Skills { json } => match skills_command(json) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("harsnake: {e:#}");
                3
            }
        },
        Command::SelfUpdate {
            check,
            json,
            version,
            rollback,
            force,
        } => {
            let runtime = match runtime() {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("harsnake: cannot start runtime: {e}");
                    std::process::exit(1);
                }
            };
            match runtime.block_on(harsnake::update::run(harsnake::update::UpdateOptions {
                check,
                json,
                version,
                rollback,
                force,
            })) {
                Ok(code) => code,
                Err(e) => {
                    eprintln!("harsnake: {e:#}");
                    1
                }
            }
        }
        Command::Acp => {
            let runtime = match runtime() {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("harsnake: cannot start runtime: {e}");
                    std::process::exit(1);
                }
            };
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            match runtime.block_on(harsnake::acp::run(cwd)) {
                Ok(()) => 0,
                Err(e) => {
                    let message = format!("{e:#}");
                    eprintln!("harsnake: {message}");
                    if message.to_lowercase().contains("config") {
                        3
                    } else {
                        1
                    }
                }
            }
        }
        Command::Run {
            prompt,
            model,
            thinking,
            agent,
            api_key,
            cwd,
            max_turn_requests,
            timeout,
            output,
            quiet,
            no_instructions,
            no_skills,
            cancel_children,
            skills,
        } => {
            let runtime = match runtime() {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("harsnake: cannot start runtime: {e}");
                    std::process::exit(1);
                }
            };
            match runtime.block_on(run_command(RunOptions {
                prompt,
                model,
                thinking,
                agent,
                api_key,
                cwd,
                max_turn_requests,
                timeout,
                output,
                quiet,
                no_instructions,
                no_skills,
                cancel_children,
                forced_skills: skills,
            })) {
                Ok(code) => code,
                Err(e) => {
                    eprintln!("harsnake: {e:#}");
                    3
                }
            }
        }
    };
    std::process::exit(code);
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(Into::into)
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    runtime()
        .expect("cannot start tokio runtime")
        .block_on(future)
}

fn init_logging() {
    let filter = std::env::var("HARSNAKE_LOG").unwrap_or_else(|_| "warn".into());
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(filter)
        .try_init();
}

async fn models_command(provider: Option<String>, refresh: bool, json_output: bool) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let mut config = Config::load(&cwd)?;
    if refresh {
        let targets = match &provider {
            Some(id) => {
                let Some((id, cfg)) = config.provider_for(id) else {
                    bail!("unknown provider '{id}'");
                };
                vec![(id.clone(), cfg.clone())]
            }
            None => config
                .providers
                .iter()
                .filter(|(_, cfg)| cfg.enabled && cfg.models != ModelSource::Explicit)
                .map(|(id, cfg)| (id.clone(), cfg.clone()))
                .collect(),
        };
        if targets.is_empty() {
            bail!("no provider supports model discovery");
        }
        let mut failures = Vec::new();
        for (id, cfg) in &targets {
            match catalog::refresh_provider(id, cfg).await {
                Ok(count) => eprintln!("refreshed {id}: {count} models"),
                Err(error) => {
                    failures.push(format!("{id}: {error:#}"));
                    eprintln!("harsnake: cannot refresh {id}: {error:#}");
                }
            }
        }
        if !failures.is_empty() {
            bail!("model refresh failed for {} provider(s)", failures.len());
        }
        config = Config::load(&cwd)?;
    }
    let models = config
        .models
        .iter()
        .filter(|model| {
            provider
                .as_ref()
                .map(|id| &model.provider == id)
                .unwrap_or(true)
        })
        .collect::<Vec<_>>();
    if json_output {
        let mut values = Vec::new();
        for model in models {
            let resolved = auth::resolve(
                config.provider(model).expect("validated provider"),
                &model.provider,
            )
            .await;
            let (available, auth_status) = match resolved {
                Ok(auth) => (true, auth.redacted_summary()),
                Err(error) => (
                    false,
                    json!({"available": false, "reason": format!("{error:#}")}),
                ),
            };
            values.push(json!({
                "id": model.id,
                "provider": model.provider,
                "api": config.provider(model).map(|p| p.effective_api().as_str()).unwrap_or(""),
                "model": model.model,
                "name": model.display_name(),
                "display_name": model.display_name(),
                "context_window": model.context_window,
                "max_output_tokens": model.max_output_tokens,
                "type": if model.input.as_ref().map(|i| i.iter().any(|v| v == "image")).unwrap_or(false) { "multimodal" } else { "text" },
                "reasoning": model.reasoning,
                "input": model.input,
                "cost": model.cost,
                "thinking": {
                    "levels": model.thinking.levels,
                    "default": model.effective_default_thinking(&config.default_thinking),
                    "provider_values": model.thinking.provider_values,
                    "visible": model.thinking.visible,
                    "always_thinking": model.thinking.always_thinking,
                    "format": model.effective_format()
                },
                "default_thinking": model.effective_default_thinking(&config.default_thinking),
                "available": available,
                "auth": auth_status,
                "source": match model.source {
                    ModelSource::Dynamic => "discovered",
                    ModelSource::Builtin => "builtin",
                    ModelSource::Explicit => "explicit",
                }
            }));
        }
        let value = json!({
            "default_model": config.default_model,
            "default_provider": config.default_provider,
            "models": values
        });
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        let mut current = "";
        for model in models {
            if current != model.provider {
                if !current.is_empty() {
                    println!();
                }
                current = &model.provider;
                let name = config
                    .providers
                    .get(current)
                    .map(|provider| provider.display_name())
                    .unwrap_or("");
                println!("{current}  {name}");
            }
            println!(
                "  {:<40} {:<10} thinking: {}",
                model.id,
                format_tokens(model.context_window),
                model.thinking.levels.join(",")
            );
        }
    }
    Ok(())
}

fn providers_command(action: ProviderAction) -> Result<()> {
    let cwd = std::env::current_dir()?;
    match action {
        ProviderAction::List { json } => {
            let config = Config::load(&cwd).ok();
            let mut providers = Vec::new();
            let mut configured_ids = Vec::new();
            for builtin in catalog::provider_catalog() {
                configured_ids.push(builtin.id.to_string());
                let configured = config
                    .as_ref()
                    .and_then(|config| config.providers.get(builtin.id));
                providers.push(json!({
                    "id": builtin.id,
                    "name": configured.and_then(|p| p.name.as_deref()).unwrap_or(builtin.name),
                    "api": configured.map(|p| p.effective_api().as_str()).unwrap_or(builtin.api.as_str()),
                    "base_url": configured.map(|p| p.base_url.clone()).unwrap_or_else(|| builtin.base_url.to_string()),
                    "auth": configured.map(|p| p.effective_auth().as_str()).unwrap_or("api_key"),
                    "configured": configured.is_some(),
                    "enabled": configured.map(|p| p.enabled).unwrap_or(false),
                    "models": config.as_ref().map(|config| config.models_for_provider(builtin.id).len()).unwrap_or(0)
                }));
            }
            if let Some(config) = &config {
                for (id, configured) in &config.providers {
                    if configured_ids.contains(id) {
                        continue;
                    }
                    providers.push(json!({
                        "id": id,
                        "name": if configured.display_name().is_empty() { id.as_str() } else { configured.display_name() },
                        "api": configured.effective_api().as_str(),
                        "base_url": configured.base_url,
                        "auth": configured.effective_auth().as_str(),
                        "configured": true,
                        "enabled": configured.enabled,
                        "models": config.models_for_provider(id).len()
                    }));
                }
            }
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({"providers": providers}))?
                );
            } else {
                println!(
                    "{:<14} {:<28} {:<12} {:<10} {:<10} MODELS",
                    "ID", "NAME", "API", "AUTH", "CONFIGURED"
                );
                for provider in providers {
                    println!(
                        "{:<14} {:<28} {:<12} {:<10} {:<10} {}",
                        provider["id"].as_str().unwrap_or(""),
                        provider["name"].as_str().unwrap_or(""),
                        provider["api"].as_str().unwrap_or(""),
                        provider["auth"].as_str().unwrap_or(""),
                        if provider["configured"].as_bool().unwrap_or(false) {
                            "yes"
                        } else {
                            "no"
                        },
                        provider["models"].as_u64().unwrap_or(0)
                    );
                }
            }
        }
        ProviderAction::Add {
            id,
            api,
            base_url,
            auth,
            api_key_env,
            models_url,
            name,
            force,
        } => {
            let builtin = catalog::builtin_provider(&id);
            let api = api
                .map(|value| parse_api(&value))
                .transpose()?
                .or_else(|| builtin.as_ref().map(|p| p.api))
                .unwrap_or(ApiKind::OpenaiCompletions);
            let base_url = base_url
                .or_else(|| builtin.as_ref().map(|p| p.base_url.to_string()))
                .unwrap_or_default();
            if base_url.is_empty() {
                bail!("provider '{id}' needs --base-url");
            }
            let auth = auth.unwrap_or_else(|| {
                if id == "local" {
                    "none".into()
                } else {
                    "api_key".into()
                }
            });
            let path = config_target(&cwd);
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            if !force {
                if let Ok(value) = toml::from_str::<toml::Value>(&text) {
                    if value.get("providers").and_then(|p| p.get(&id)).is_some() {
                        bail!("provider '{id}' already exists in {}", path.display());
                    }
                }
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut block = String::new();
            block.push_str(&format!("\n[providers.{id}]\n"));
            block.push_str(&format!("api = {:?}\n", api.as_str()));
            block.push_str(&format!("base_url = {:?}\n", base_url));
            block.push_str(&format!("auth = {:?}\n", auth));
            if let Some(name) = name.or_else(|| builtin.as_ref().map(|p| p.name.to_string())) {
                block.push_str(&format!("name = {:?}\n", name));
            }
            if let Some(env) =
                api_key_env.or_else(|| builtin.as_ref().and_then(|p| p.api_key_env.clone()))
            {
                block.push_str(&format!("api_key_env = {:?}\n", env));
            }
            if let Some(url) =
                models_url.or_else(|| builtin.as_ref().and_then(|p| p.models_url.clone()))
            {
                block.push_str(&format!("models_url = {:?}\n", url));
            }
            block.push_str("models = \"dynamic\"\n");
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)?;
            use std::io::Write;
            file.write_all(block.as_bytes())?;
            println!("Added provider '{id}' to {}", path.display());
            println!("Configure credentials with: harsnake auth login {id} --mode {auth}");
        }
        ProviderAction::Remove { id, yes } => {
            let path = config_target(&cwd);
            if !yes {
                use std::io::IsTerminal;
                if std::io::stdin().is_terminal() {
                    eprintln!("Remove provider '{id}' and its stored credential? [y/N]");
                    let mut answer = String::new();
                    std::io::stdin().read_line(&mut answer)?;
                    if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
                        println!("Cancelled");
                        return Ok(());
                    }
                } else {
                    bail!("refusing to remove provider '{id}' without --yes");
                }
            }
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            let mut value: toml::Value =
                toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
            let removed = value
                .get_mut("providers")
                .and_then(|providers| providers.as_table_mut())
                .and_then(|providers| providers.remove(&id))
                .is_some();
            if !removed {
                bail!("provider '{id}' is not in {}", path.display());
            }
            atomic_write(&path, toml::to_string_pretty(&value)?.as_bytes())?;
            let _ = auth::logout(&id);
            println!("Removed provider '{id}' from {}", path.display());
        }
    }
    Ok(())
}

fn auth_command(action: AuthAction) -> Result<()> {
    let cwd = std::env::current_dir()?;
    match action {
        AuthAction::Login {
            provider,
            mode,
            api_key,
        } => match mode.as_str() {
            "api-key" | "api_key" => {
                let key = match api_key {
                    Some(key) => key,
                    None => {
                        eprintln!("Paste the API key for '{provider}' and press Enter:");
                        let mut line = String::new();
                        std::io::stdin().read_line(&mut line)?;
                        line.trim().to_string()
                    }
                };
                auth::set_api_key(&provider, &key)?;
                println!("Stored API key for '{provider}' in {}", auth_path_display());
            }
            "oauth" => {
                let config = Config::load(&cwd)?;
                let Some((id, provider_cfg)) = config.provider_for(&provider) else {
                    bail!("unknown provider '{provider}'");
                };
                let oauth = provider_cfg
                    .oauth
                    .as_ref()
                    .with_context(|| format!("provider '{provider}' has no OAuth configuration"))?;
                let stored = block_on(auth::login_oauth(id, oauth))?;
                println!(
                    "Authenticated '{provider}' with OAuth{}",
                    stored
                        .account
                        .map(|account| format!(" as {account}"))
                        .unwrap_or_default()
                );
            }
            other => bail!("unknown auth mode '{other}'; use api-key or oauth"),
        },
        AuthAction::Status { json } => {
            let stored = auth::status()?;
            let config = Config::load(&cwd).ok();
            let mut configured = Vec::new();
            if let Some(config) = &config {
                for (id, provider_cfg) in &config.providers {
                    let resolved = auth::resolve_sync(provider_cfg, id);
                    configured.push(match resolved {
                        Ok(value) => json!({
                            "provider": id,
                            "configured": true,
                            "available": true,
                            "auth": value.redacted_summary()
                        }),
                        Err(error) => json!({
                            "provider": id,
                            "configured": true,
                            "available": false,
                            "reason": format!("{error:#}")
                        }),
                    });
                }
            }
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "auth_file": stored["auth_file"],
                        "stored": stored["providers"],
                        "providers": configured
                    }))?
                );
            } else {
                println!("Auth file: {}", auth_path_display());
                for provider in &configured {
                    println!(
                        "{:<16} {:<10} {}",
                        provider["provider"].as_str().unwrap_or(""),
                        if provider["available"].as_bool().unwrap_or(false) {
                            "ready"
                        } else {
                            "missing"
                        },
                        provider["reason"].as_str().unwrap_or("")
                    );
                }
            }
        }
        AuthAction::Logout { provider } => {
            if auth::logout(&provider)? {
                println!("Removed stored credential for '{provider}'");
            } else {
                println!("No stored credential for '{provider}'");
            }
        }
    }
    Ok(())
}

fn agents_command(action: AgentAction) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let config = Config::load(&cwd)?;
    match action {
        AgentAction::List { json } => {
            let profiles = config.agent_profiles();
            if json {
                let values = profiles
                    .values()
                    .map(|profile| {
                        json!({
                            "name": profile.name,
                            "description": profile.description,
                            "tools": profile.tools,
                            "model": profile.model,
                            "thinking": profile.thinking,
                            "max_turn_requests": profile.max_turn_requests,
                            "max_duration_secs": profile.max_duration_secs,
                            "allow_subagents": profile.allow_subagents,
                            "read_only": profile.read_only
                        })
                    })
                    .collect::<Vec<_>>();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({"agents": values}))?
                );
            } else {
                println!(
                    "{:<12} {:<10} {:<8} DESCRIPTION",
                    "NAME", "THINKING", "SUBAGENTS"
                );
                for profile in profiles.values() {
                    println!(
                        "{:<12} {:<10} {:<8} {}",
                        profile.name,
                        profile.thinking.as_deref().unwrap_or("-"),
                        if profile.allow_subagents { "yes" } else { "no" },
                        profile.description
                    );
                }
            }
        }
    }
    Ok(())
}

fn config_command(action: ConfigAction) -> Result<()> {
    let cwd = std::env::current_dir()?;
    match action {
        ConfigAction::Migrate { to } => {
            if to != 3 {
                bail!("only --to 3 is supported");
            }
            let path = config_target(&cwd);
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            let mut value: toml::Value =
                toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
            let mut migrated = 0usize;
            if let Some(providers) = value
                .get_mut("providers")
                .and_then(toml::Value::as_table_mut)
            {
                for (id, provider) in providers.iter_mut() {
                    let Some(table) = provider.as_table_mut() else {
                        continue;
                    };
                    if table.contains_key("api") {
                        table.remove("kind");
                        continue;
                    }
                    let Some(kind) = table.get("kind").and_then(toml::Value::as_str) else {
                        continue;
                    };
                    let api = match kind {
                        "openai" => "openai-completions",
                        "anthropic" => "anthropic-messages",
                        "mock" => "mock",
                        other => bail!("provider '{id}' has unknown kind '{other}'"),
                    };
                    table.remove("kind");
                    table.insert("api".into(), toml::Value::String(api.into()));
                    migrated += 1;
                }
            }
            atomic_write(&path, toml::to_string_pretty(&value)?.as_bytes())?;
            println!(
                "Migrated {migrated} provider(s) to the 1.3 format in {}",
                path.display()
            );
        }
    }
    Ok(())
}

fn skills_command(json_output: bool) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let config = Config::load(&cwd)?;
    let registry = SkillRegistry::discover(&config.skills, &cwd)?;
    if json_output {
        let mut skills = registry
            .skills()
            .iter()
            .map(|s| {
                json!({
                    "name": s.name,
                    "description": s.description,
                    "path": s.path,
                    "source": s.source,
                    "model_invocable": s.model_invocable,
                    "status": "loaded"
                })
            })
            .collect::<Vec<_>>();
        skills.extend(registry.skipped().iter().map(|s| {
            json!({
                "name": s.name,
                "description": "",
                "path": s.path,
                "source": "ignored",
                "model_invocable": false,
                "status": if s.invalid { "invalid" } else { "skipped" },
                "reason": s.reason
            })
        }));
        let value = json!({"skills": skills});
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!("{:<24} {:<8} {:<8} PATH", "NAME", "MODEL", "SOURCE");
        for s in registry.skills() {
            println!(
                "{:<24} {:<8} {:<8} {}",
                s.name,
                if s.model_invocable { "yes" } else { "no" },
                s.source,
                s.path.display()
            );
        }
    }
    Ok(())
}

struct RunOptions {
    prompt: Option<String>,
    model: Option<String>,
    thinking: Option<String>,
    agent: Option<String>,
    api_key: Option<String>,
    cwd: Option<PathBuf>,
    max_turn_requests: usize,
    timeout: Option<String>,
    output: String,
    quiet: bool,
    no_instructions: bool,
    no_skills: bool,
    cancel_children: bool,
    forced_skills: Vec<String>,
}

async fn run_command(options: RunOptions) -> Result<i32> {
    let cwd = options.cwd.unwrap_or(std::env::current_dir()?);
    let cwd = cwd
        .canonicalize()
        .with_context(|| format!("cannot use cwd {}", cwd.display()))?;
    let mut config = Config::load(&cwd)?;
    if options.max_turn_requests > 0 {
        config.max_turn_requests = options.max_turn_requests;
    }
    let profile = options
        .agent
        .as_deref()
        .map(|name| config.agent_profile(name))
        .transpose()?;
    let model_id = options
        .model
        .clone()
        .or_else(|| profile.as_ref().and_then(|profile| profile.model.clone()));
    let model = match model_id {
        Some(id) => config
            .model(&id)
            .cloned()
            .with_context(|| format!("unknown model '{id}'"))?,
        None => config.resolved_default_model()?.clone(),
    };
    let thinking = options
        .thinking
        .clone()
        .or_else(|| {
            profile
                .as_ref()
                .and_then(|profile| profile.thinking.clone())
        })
        .unwrap_or_else(|| model.effective_default_thinking(&config.default_thinking));
    if !model.supports_thinking(&thinking) {
        bail!(
            "model '{}' does not support thinking '{}'; supported: {}",
            model.id,
            thinking,
            model.thinking.levels.join(", ")
        );
    }
    if let Some(key) = options.api_key {
        if let Some(provider) = config.providers.get_mut(&model.provider) {
            provider.runtime_api_key = Some(key);
        }
    }
    let mut skills_config = config.skills.clone();
    if options.no_skills {
        skills_config.enabled = false;
    }
    let config = Arc::new(config);
    let skills = Arc::new(SkillRegistry::discover(&skills_config, &cwd)?);
    for name in &options.forced_skills {
        if skills.find(name).is_none() {
            eprintln!("harsnake: unknown skill '{name}'");
            return Ok(2);
        }
    }
    if let Some(text) = &options.prompt {
        if let Some(rest) = text.trim_start().strip_prefix("/skill:") {
            let name = rest.split_whitespace().next().unwrap_or("");
            if skills.find(name).is_none() {
                eprintln!("harsnake: unknown skill '{name}'");
                return Ok(2);
            }
        }
    }
    let mcp = McpManager::connect(&config.mcp, Vec::new()).await?;
    let mut tools = ToolRegistry::new(cwd.clone())
        .with_skill_roots(skills.roots().to_vec(), skills_config.allow_write)
        .with_mcp(mcp);
    if let Some(profile) = &profile {
        tools = tools.with_allowed_tools(profile.tools.clone());
    }
    let tools = Arc::new(tools);
    let agent = match profile {
        Some(profile) => {
            let manager = SubagentManager::root(
                config.clone(),
                skills.clone(),
                tools.clone(),
                !options.no_instructions,
            );
            Arc::new(
                Agent::new_with_profile(
                    config.clone(),
                    skills,
                    tools,
                    !options.no_instructions,
                    profile,
                    0,
                )
                .with_subagents(manager),
            )
        }
        None => Arc::new(Agent::new(
            config.clone(),
            skills,
            tools,
            !options.no_instructions,
        )),
    };
    let prompt = match options.prompt {
        Some(p) if p != "-" => p,
        _ => read_stdin()?,
    };
    if prompt.trim().is_empty() {
        bail!("prompt is empty");
    }
    let cancel = CancellationToken::new();
    let cancel_for_signal = cancel.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            cancel_for_signal.cancel();
        }
    });
    let session = Arc::new(
        SessionRuntime::new(
            format!("sess_{}", ulid::Ulid::new()),
            cwd,
            model.id.clone(),
            thinking,
        )
        .with_subagents(agent.subagents().expect("root agent has subagents")),
    );
    let sink: Arc<dyn EventSink> = if options.output == "ndjson" {
        Arc::new(NdjsonSink::new())
    } else {
        Arc::new(TextSink::new(options.quiet))
    };
    let run = agent.run_turn(
        session,
        prompt,
        options.forced_skills,
        sink.as_ref(),
        cancel.clone(),
        options.cancel_children,
    );
    let result = if let Some(timeout) = options.timeout {
        let duration = parse_duration(&timeout)?;
        tokio::select! {
            _ = tokio::time::sleep(duration) => {
                cancel.cancel();
                sink.emit(AgentEvent::Error {
                    code: "timeout".into(),
                    message: format!("turn timed out after {timeout}"),
                    retryable: false,
                });
                return Ok(1);
            }
            r = run => r,
        }
    } else {
        run.await
    };
    match result {
        Ok(StopReason::EndTurn) => Ok(0),
        Ok(StopReason::Cancelled) => Ok(130),
        Ok(_) => Ok(1),
        Err(e) => {
            sink.emit(AgentEvent::TurnFinished {
                stop_reason: if cancel.is_cancelled() {
                    "cancelled".into()
                } else {
                    "error".into()
                },
            });
            if cancel.is_cancelled() {
                Ok(130)
            } else {
                let message = format!("{e:#}");
                eprintln!("harsnake: {message}");
                if message.contains("HTTP 401")
                    || message.contains("HTTP 403")
                    || message.to_lowercase().contains("auth")
                {
                    Ok(3)
                } else {
                    Ok(1)
                }
            }
        }
    }
}

fn parse_api(value: &str) -> Result<ApiKind> {
    match value {
        "openai-completions" => Ok(ApiKind::OpenaiCompletions),
        "openai-responses" => Ok(ApiKind::OpenaiResponses),
        "anthropic-messages" => Ok(ApiKind::AnthropicMessages),
        "google-generative-ai" => Ok(ApiKind::GoogleGenerativeAi),
        "mock" => Ok(ApiKind::Mock),
        other => bail!(
            "unknown API '{other}'; use openai-completions, openai-responses, anthropic-messages or google-generative-ai"
        ),
    }
}

fn config_target(cwd: &Path) -> PathBuf {
    if let Ok(path) = std::env::var("HARSNAKE_CONFIG") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    let project = cwd.join("harsnake.toml");
    if project.is_file() {
        return project;
    }
    dirs::config_dir()
        .unwrap_or_else(|| cwd.to_path_buf())
        .join("harsnake")
        .join("config.toml")
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn auth_path_display() -> String {
    auth::auth_path()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "<unavailable>".into())
}

fn read_stdin() -> Result<String> {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;
    Ok(text)
}

fn parse_duration(value: &str) -> Result<Duration> {
    let value = value.trim();
    if let Some(ms) = value.strip_suffix("ms") {
        return Ok(Duration::from_millis(ms.parse()?));
    }
    if let Some(s) = value.strip_suffix('s') {
        return Ok(Duration::from_secs(s.parse()?));
    }
    if let Some(m) = value.strip_suffix('m') {
        return Ok(Duration::from_secs(m.parse::<u64>()? * 60));
    }
    if let Some(h) = value.strip_suffix('h') {
        return Ok(Duration::from_secs(h.parse::<u64>()? * 3600));
    }
    Ok(Duration::from_secs(value.parse()?))
}

fn format_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{}M", n / 1_000_000)
    } else if n >= 1_000 {
        format!("{}k", n / 1_000)
    } else {
        n.to_string()
    }
}

struct TextSink {
    quiet: bool,
}

impl TextSink {
    fn new(quiet: bool) -> Self {
        Self { quiet }
    }
}

impl EventSink for TextSink {
    fn emit(&self, event: AgentEvent) {
        match event {
            AgentEvent::Text { text, .. } => {
                print!("{text}");
                use std::io::Write;
                let _ = std::io::stdout().flush();
            }
            AgentEvent::Thinking { text, .. } => {
                if !self.quiet {
                    eprintln!("\x1b[2m[thinking] {}\x1b[0m", truncate(&text, 200));
                }
            }
            AgentEvent::ToolCall { title, .. } => {
                if !self.quiet {
                    eprintln!("→ {title}");
                }
            }
            AgentEvent::ToolUpdate {
                status, content, ..
            } => {
                if !self.quiet {
                    let marker = match status {
                        harsnake::events::ToolStatus::Completed => "✓",
                        harsnake::events::ToolStatus::Failed => "✗",
                        harsnake::events::ToolStatus::InProgress => "…",
                        harsnake::events::ToolStatus::Pending => "·",
                    };
                    if let Some(content) = content {
                        eprintln!(
                            "{marker} {}",
                            truncate(content.lines().next().unwrap_or(""), 160)
                        );
                    } else {
                        eprintln!("{marker}");
                    }
                }
            }
            AgentEvent::CompactionStarted {
                reason,
                tokens_before,
            } => {
                eprintln!("[compaction] {reason} ({tokens_before} tokens)");
            }
            AgentEvent::CompactionFinished {
                tokens_before,
                tokens_after,
                ..
            } => {
                eprintln!("[compaction] {tokens_before} -> {tokens_after} tokens");
            }
            AgentEvent::Error { message, .. } => eprintln!("harsnake: {message}"),
            AgentEvent::TurnStarted { .. } | AgentEvent::Usage { .. } => {}
            AgentEvent::TokenUsage { .. } => {}
            AgentEvent::TurnFinished { .. } => {
                println!();
            }
        }
    }
}

struct NdjsonSink {
    seq: AtomicU64,
}

impl NdjsonSink {
    fn new() -> Self {
        Self {
            seq: AtomicU64::new(1),
        }
    }
    fn emit_json(&self, value: serde_json::Value) {
        println!("{value}");
    }
    fn seq(&self) -> u64 {
        self.seq.fetch_add(1, Ordering::SeqCst)
    }
}

impl EventSink for NdjsonSink {
    fn emit(&self, event: AgentEvent) {
        let seq = self.seq();
        let ts = time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default();
        let value = match event {
            AgentEvent::TurnStarted { model, thinking } => json!({
                "type": "turn_started", "seq": seq, "ts": ts, "model": model, "thinking": thinking
            }),
            AgentEvent::Text { text, message_id } => json!({
                "type": "agent_message_chunk", "seq": seq, "ts": ts, "messageId": message_id, "text": text
            }),
            AgentEvent::Thinking { text, message_id } => json!({
                "type": "agent_thought_chunk", "seq": seq, "ts": ts, "messageId": message_id, "text": text
            }),
            AgentEvent::ToolCall {
                id,
                name,
                title,
                kind,
                input,
                ..
            } => json!({
                "type": "tool_call", "seq": seq, "ts": ts, "toolCallId": id,
                "name": name, "title": title, "kind": kind, "status": "pending", "input": input
            }),
            AgentEvent::ToolUpdate {
                id,
                status,
                content,
                diff,
                ..
            } => {
                let mut v = json!({
                    "type": "tool_call_update", "seq": seq, "ts": ts,
                    "toolCallId": id, "status": status.as_str()
                });
                if let Some(content) = content {
                    v["output"] = json!(content);
                }
                if let Some(diff) = diff {
                    v["diff"] = json!({"path": diff.path, "oldText": diff.old_text, "newText": diff.new_text});
                }
                v
            }
            AgentEvent::Usage { used, size } => json!({
                "type": "usage_update", "seq": seq, "ts": ts, "used": used, "size": size
            }),
            AgentEvent::TokenUsage {
                input,
                output,
                cost,
            } => json!({
                "type": "token_usage", "seq": seq, "ts": ts, "input": input, "output": output, "total": input + output, "cost": cost
            }),
            AgentEvent::CompactionStarted {
                reason,
                tokens_before,
            } => json!({
                "type": "compaction_started", "seq": seq, "ts": ts,
                "reason": reason, "tokensBefore": tokens_before
            }),
            AgentEvent::CompactionFinished {
                tokens_before,
                tokens_after,
                summary_chars,
            } => json!({
                "type": "compaction_finished", "seq": seq, "ts": ts,
                "tokensBefore": tokens_before, "tokensAfter": tokens_after, "summaryChars": summary_chars
            }),
            AgentEvent::TurnFinished { stop_reason } => json!({
                "type": "turn_finished", "seq": seq, "ts": ts, "stopReason": stop_reason
            }),
            AgentEvent::Error {
                code,
                message,
                retryable,
            } => json!({
                "type": "error", "seq": seq, "ts": ts, "code": code, "message": message, "retryable": retryable
            }),
        };
        self.emit_json(value);
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &s[..end])
}
