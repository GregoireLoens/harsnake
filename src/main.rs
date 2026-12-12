#![allow(clippy::collapsible_if)]

use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use harsnake::agent::{Agent, SessionRuntime};
use harsnake::config::Config;
use harsnake::events::{AgentEvent, EventSink};
use harsnake::mcp::McpManager;
use harsnake::messages::StopReason;
use harsnake::skills::SkillRegistry;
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
        #[arg(long = "skill")]
        skills: Vec<String>,
    },
    /// List configured models.
    Models {
        #[arg(long)]
        json: bool,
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

fn main() {
    let cli = Cli::parse();
    init_logging();
    let code = match cli.command {
        Command::Models { json } => match models_command(json) {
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
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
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
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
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
            cwd,
            max_turn_requests,
            timeout,
            output,
            quiet,
            no_instructions,
            no_skills,
            skills,
        } => {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("harsnake: cannot start runtime: {e}");
                    std::process::exit(1);
                }
            };
            match runtime.block_on(run_command(
                prompt,
                model,
                thinking,
                cwd,
                max_turn_requests,
                timeout,
                output,
                quiet,
                no_instructions,
                no_skills,
                skills,
            )) {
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

fn init_logging() {
    let filter = std::env::var("HARSNAKE_LOG").unwrap_or_else(|_| "warn".into());
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(filter)
        .try_init();
}

fn models_command(json_output: bool) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let config = Config::load(&cwd)?;
    if json_output {
        let value = json!({
            "default_model": config.default_model,
            "models": config.models.iter().map(|m| json!({
                "id": m.id,
                "provider": m.provider,
                "model": m.model,
                "display_name": m.display_name(),
                "context_window": m.context_window,
                "max_output_tokens": m.max_output_tokens,
                "thinking": m.thinking,
                "default_thinking": m.effective_default_thinking(&config.default_thinking),
            })).collect::<Vec<_>>()
        });
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "{:<20} {:<12} {:<28} {:<10} THINKING",
            "ID", "PROVIDER", "MODEL", "CONTEXT"
        );
        for m in &config.models {
            println!(
                "{:<20} {:<12} {:<28} {:<10} {}",
                m.id,
                m.provider,
                m.model,
                format_tokens(m.context_window),
                m.thinking.join(",")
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

#[allow(clippy::too_many_arguments)]
async fn run_command(
    prompt: Option<String>,
    model: Option<String>,
    thinking: Option<String>,
    cwd: Option<PathBuf>,
    max_turn_requests: usize,
    timeout: Option<String>,
    output: String,
    quiet: bool,
    no_instructions: bool,
    no_skills: bool,
    forced_skills: Vec<String>,
) -> Result<i32> {
    let cwd = cwd.unwrap_or(std::env::current_dir()?);
    let cwd = cwd
        .canonicalize()
        .with_context(|| format!("cannot use cwd {}", cwd.display()))?;
    let mut config = Config::load(&cwd)?;
    if max_turn_requests > 0 {
        config.max_turn_requests = max_turn_requests;
    }
    let model = match model {
        Some(id) => config
            .model(&id)
            .cloned()
            .with_context(|| format!("unknown model '{id}'"))?,
        None => config.resolved_default_model()?.clone(),
    };
    let thinking =
        thinking.unwrap_or_else(|| model.effective_default_thinking(&config.default_thinking));
    if !model.supports_thinking(&thinking) {
        bail!(
            "model '{}' does not support thinking '{}'; supported: {}",
            model.id,
            thinking,
            model.thinking.join(", ")
        );
    }
    let mut skills_config = config.skills.clone();
    if no_skills {
        skills_config.enabled = false;
    }
    let config = Arc::new(config);
    let skills = Arc::new(SkillRegistry::discover(&skills_config, &cwd)?);
    for name in &forced_skills {
        if skills.find(name).is_none() {
            eprintln!("harsnake: unknown skill '{name}'");
            return Ok(2);
        }
    }
    let prompt_for_skill = prompt.clone();
    if let Some(text) = &prompt_for_skill {
        if let Some(rest) = text.trim_start().strip_prefix("/skill:") {
            let name = rest.split_whitespace().next().unwrap_or("");
            if skills.find(name).is_none() {
                eprintln!("harsnake: unknown skill '{name}'");
                return Ok(2);
            }
        }
    }
    let mcp = McpManager::connect(&config.mcp, Vec::new()).await?;
    let tools = Arc::new(
        ToolRegistry::new(cwd.clone())
            .with_skill_roots(skills.roots().to_vec(), skills_config.allow_write)
            .with_mcp(mcp),
    );
    let agent = Arc::new(Agent::new(config.clone(), skills, tools, !no_instructions));
    let prompt = match prompt {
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
    let session = Arc::new(SessionRuntime::new(
        format!("sess_{}", ulid::Ulid::new()),
        cwd,
        model.id.clone(),
        thinking,
    ));
    let sink: Arc<dyn EventSink> = if output == "ndjson" {
        Arc::new(NdjsonSink::new())
    } else {
        Arc::new(TextSink::new(quiet))
    };
    let run = agent.run_turn(
        session,
        prompt,
        forced_skills,
        sink.as_ref(),
        cancel.clone(),
    );
    let result = if let Some(timeout) = timeout {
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
