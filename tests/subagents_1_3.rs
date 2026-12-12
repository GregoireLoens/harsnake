mod common;

use std::path::Path;
use std::sync::Arc;

use common::*;
use harsnake::config::Config;
use harsnake::skills::SkillRegistry;
use harsnake::subagent::{Isolation, SpawnRequest, SubagentManager};
use harsnake::tools::ToolRegistry;
use harsnake::worktree;
use serial_test::serial;
use tempfile::TempDir;

fn run_ndjson(
    dir: &TempDir,
    config: &Path,
    scenario: &Path,
    prompt: &str,
) -> (std::process::Output, Vec<serde_json::Value>) {
    let output = cli_command(dir.path(), config, scenario)
        .args(["run", "--output", "ndjson", prompt])
        .output()
        .unwrap();
    let events = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .collect::<Vec<_>>();
    (output, events)
}

fn git_init(dir: &Path) {
    std::process::Command::new("git")
        .arg("init")
        .arg("-q")
        .current_dir(dir)
        .status()
        .unwrap();
    std::process::Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ])
        .current_dir(dir)
        .status()
        .unwrap();
}

#[test]
fn blocking_explore_subagent_returns_result() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[
            {"prompt_contains":"delegate","emit":{"tool_calls":[{"id":"s1","name":"spawn_agent","arguments":{"description":"look","prompt":"investigate","agent":"explore"}}]}},
            {"prompt_contains":"investigate","emit":{"text":"child findings","stop_reason":"end_turn","usage":{"input":100,"output":50,"total":150}}},
            {"prompt_contains":"delegate","emit":{"text":"parent done","stop_reason":"end_turn"}}
        ]}"#,
    );
    let (output, events) = run_ndjson(&tmp, &config, &scenario, "delegate");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("child findings"), "{text}");
    assert!(text.contains("parent done"), "{text}");
    let completed = events
        .iter()
        .find(|event| event["type"] == "tool_call_update" && event["status"] == "completed");
    assert!(completed.is_some(), "{events:?}");
    let result = completed.unwrap()["output"].as_str().unwrap();
    assert!(result.contains("\"input\": 100"), "{result}");
    assert!(result.contains("\"output\": 50"), "{result}");
    assert!(result.contains("\"total\": 150"), "{result}");
    assert!(result.contains("\"cost\": 0.0"), "{result}");
    assert!(result.contains("\"status\": \"completed\""), "{result}");
    assert!(
        events
            .iter()
            .any(|event| { event["type"] == "token_usage" && event["total"] == 150 }),
        "{events:?}"
    );
}

#[test]
fn read_only_profile_cannot_write() {
    let tmp = TempDir::new().unwrap();
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[
            {"prompt_contains":"delegate","emit":{"tool_calls":[{"id":"s1","name":"spawn_agent","arguments":{"description":"look","prompt":"investigate","agent":"explore"}}]}},
            {"prompt_contains":"investigate","emit":{"tool_calls":[{"id":"w1","name":"write_file","arguments":{"path":"forbidden.txt","content":"nope"}}]}},
            {"prompt_contains":"investigate","emit":{"text":"child finished","stop_reason":"end_turn"}},
            {"prompt_contains":"delegate","emit":{"text":"parent done","stop_reason":"end_turn"}}
        ]}"#,
    );
    let (output, _) = run_ndjson(&tmp, &config, &scenario, "delegate");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!tmp.path().join("forbidden.txt").exists());
}

#[test]
fn background_worktree_auto_applies_and_cleans_up() {
    let tmp = TempDir::new().unwrap();
    git_init(tmp.path());
    let config = write_config(tmp.path(), 128000, 8192, 8192);
    let worktrees = tmp.path().join("worktrees");
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[
            {"prompt_contains":"delegate","emit":{"tool_calls":[{"id":"s1","name":"spawn_agent","arguments":{"description":"worker","prompt":"write child","agent":"general","background":true,"isolation":"worktree","apply":true}}]}},
            {"prompt_contains":"write child","emit":{"tool_calls":[{"id":"w1","name":"write_file","arguments":{"path":"sub.txt","content":"from child\n"}}]}},
            {"prompt_contains":"write child","emit":{"text":"child wrote","stop_reason":"end_turn"}},
            {"prompt_contains":"delegate","emit":{"text":"parent done","stop_reason":"end_turn"}}
        ]}"#,
    );
    let output = cli_command(tmp.path(), &config, &scenario)
        .env("HARSNAKE_WORKTREE_DIR", &worktrees)
        .args(["run", "--output", "ndjson", "delegate"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("sub.txt")).unwrap(),
        "from child\n"
    );
    let remaining = std::fs::read_dir(&worktrees)
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(remaining, 0, "applied worktree must be cleaned up");
}

#[test]
fn worktree_apply_is_atomic_on_conflict() {
    let tmp = TempDir::new().unwrap();
    git_init(tmp.path());
    std::fs::write(tmp.path().join("shared.txt"), "base\n").unwrap();
    std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "add", "."])
        .current_dir(tmp.path())
        .status()
        .unwrap();
    std::process::Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "-m",
            "base",
        ])
        .current_dir(tmp.path())
        .status()
        .unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut tree = worktree::create(tmp.path(), "conflict").await.unwrap();
        std::fs::write(Path::new(&tree.info.path).join("shared.txt"), "child\n").unwrap();
        assert!(
            worktree::commit_if_changed(&mut tree, "conflict")
                .await
                .unwrap()
        );
        std::fs::write(tmp.path().join("shared.txt"), "parent\n").unwrap();
        let outcome = worktree::apply(&tree).await.unwrap();
        assert!(matches!(outcome, worktree::ApplyOutcome::Conflict { .. }));
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("shared.txt")).unwrap(),
            "parent\n"
        );
        worktree::remove(&tree).await.unwrap();
    });
}

#[test]
#[serial]
fn agent_apply_directly_in_parent() {
    let tmp = TempDir::new().unwrap();
    git_init(tmp.path());
    let config_path = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[
            {"prompt_contains":"write child","emit":{"tool_calls":[{"id":"w1","name":"write_file","arguments":{"path":"direct.txt","content":"direct\n"}}]}},
            {"prompt_contains":"write child","emit":{"text":"child done","stop_reason":"end_turn"}}
        ]}"#,
    );
    unsafe {
        std::env::set_var("HARSNAKE_CONFIG", &config_path);
        std::env::set_var("HARSNAKE_MOCK_SCENARIO", &scenario);
        std::env::set_var("HARSNAKE_AUTH_FILE", tmp.path().join("auth.json"));
        std::env::set_var("HARSNAKE_WORKTREE_DIR", tmp.path().join("worktrees"));
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let config = Arc::new(Config::load(tmp.path()).unwrap());
        let skills = Arc::new(SkillRegistry::discover(&config.skills, tmp.path()).unwrap());
        let tools = Arc::new(ToolRegistry::new(tmp.path().to_path_buf()));
        let manager = SubagentManager::root(config, skills, tools, true);
        let outcome = manager
            .spawn(
                SpawnRequest {
                    description: "writer".into(),
                    prompt: "write child".into(),
                    profile: "general".into(),
                    model: None,
                    thinking: None,
                    isolation: Isolation::Worktree,
                    background: false,
                    apply: false,
                    context_files: Vec::new(),
                },
                &tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(outcome.status, "completed");
        assert!(!tmp.path().join("direct.txt").exists());
        let applied = manager.apply(&outcome.agent_id, true, false).await.unwrap();
        assert_eq!(applied["status"], "applied", "{applied}");
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("direct.txt")).unwrap(),
            "direct\n"
        );
    });
    unsafe {
        std::env::remove_var("HARSNAKE_CONFIG");
        std::env::remove_var("HARSNAKE_MOCK_SCENARIO");
        std::env::remove_var("HARSNAKE_AUTH_FILE");
        std::env::remove_var("HARSNAKE_WORKTREE_DIR");
    }
}

fn manager_for(tmp: &TempDir, config_path: &Path, scenario: &Path) -> Arc<SubagentManager> {
    unsafe {
        std::env::set_var("HARSNAKE_CONFIG", config_path);
        std::env::set_var("HARSNAKE_MOCK_SCENARIO", scenario);
        std::env::set_var("HARSNAKE_AUTH_FILE", tmp.path().join("auth.json"));
    }
    let config = Arc::new(Config::load(tmp.path()).unwrap());
    let skills = Arc::new(SkillRegistry::discover(&config.skills, tmp.path()).unwrap());
    let tools = Arc::new(ToolRegistry::new(tmp.path().to_path_buf()));
    SubagentManager::root(config, skills, tools, true)
}

#[test]
#[serial]
fn send_follow_up_and_list_subagents() {
    let tmp = TempDir::new().unwrap();
    let config_path = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[
            {"prompt_contains":"first","emit":{"text":"one","stop_reason":"end_turn"}},
            {"prompt_contains":"second","emit":{"text":"two","stop_reason":"end_turn"}}
        ]}"#,
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let manager = manager_for(&tmp, &config_path, &scenario);
        let outcome = manager
            .spawn(
                SpawnRequest {
                    description: "chat".into(),
                    prompt: "first".into(),
                    profile: "general".into(),
                    model: None,
                    thinking: None,
                    isolation: Isolation::Shared,
                    background: false,
                    apply: false,
                    context_files: Vec::new(),
                },
                &tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(outcome.result.as_ref().unwrap().text, "one");
        manager.send(&outcome.agent_id, "second").await.unwrap();
        let result = manager
            .wait(&outcome.agent_id, Some(std::time::Duration::from_secs(5)))
            .await
            .unwrap();
        assert_eq!(result.result.unwrap().text, "two");
        let list = manager.list().await;
        assert_eq!(list["subagents"].as_array().unwrap().len(), 1);
    });
    unsafe {
        std::env::remove_var("HARSNAKE_CONFIG");
        std::env::remove_var("HARSNAKE_MOCK_SCENARIO");
        std::env::remove_var("HARSNAKE_AUTH_FILE");
    }
}

#[test]
#[serial]
fn fourth_active_subagent_limit_is_enforced() {
    let tmp = TempDir::new().unwrap();
    let config_path = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = write_scenario(
        tmp.path(),
        r#"{"chunk_delay_ms":400,"steps":[
            {"prompt_contains":"hold","emit":{"text":"slow one","stop_reason":"end_turn"}},
            {"prompt_contains":"hold","emit":{"text":"slow two","stop_reason":"end_turn"}},
            {"prompt_contains":"hold","emit":{"text":"slow three","stop_reason":"end_turn"}},
            {"prompt_contains":"hold","emit":{"text":"slow four","stop_reason":"end_turn"}}
        ]}"#,
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let manager = manager_for(&tmp, &config_path, &scenario);
        let mut ids = Vec::new();
        for _ in 0..4 {
            let outcome = manager
                .spawn(
                    SpawnRequest {
                        description: "hold".into(),
                        prompt: "hold".into(),
                        profile: "explore".into(),
                        model: None,
                        thinking: None,
                        isolation: Isolation::ReadOnly,
                        background: true,
                        apply: false,
                        context_files: Vec::new(),
                    },
                    &tokio_util::sync::CancellationToken::new(),
                )
                .await
                .unwrap();
            assert_eq!(outcome.status, "running");
            ids.push(outcome.agent_id);
        }
        let timed = manager
            .wait(&ids[0], Some(std::time::Duration::from_millis(1)))
            .await
            .unwrap();
        assert_eq!(timed.status, "timeout");
        let error = manager
            .spawn(
                SpawnRequest {
                    description: "fifth".into(),
                    prompt: "hold".into(),
                    profile: "explore".into(),
                    model: None,
                    thinking: None,
                    isolation: Isolation::ReadOnly,
                    background: true,
                    apply: false,
                    context_files: Vec::new(),
                },
                &tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap_err();
        assert!(format!("{error:#}").contains("maximum 4 active subagents"));
        manager.cancel_all().await;
        for id in ids {
            let _ = manager
                .wait(&id, Some(std::time::Duration::from_secs(5)))
                .await;
        }
    });
    unsafe {
        std::env::remove_var("HARSNAKE_CONFIG");
        std::env::remove_var("HARSNAKE_MOCK_SCENARIO");
        std::env::remove_var("HARSNAKE_AUTH_FILE");
    }
}

#[test]
#[serial]
fn depth_two_allows_grandchild_and_refuses_further_spawn() {
    let tmp = TempDir::new().unwrap();
    let config_path = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = write_scenario(
        tmp.path(),
        r#"{"steps":[
            {"prompt_contains":"level1","emit":{"tool_calls":[{"id":"g1","name":"spawn_agent","arguments":{"description":"grandchild","prompt":"level2","agent":"general"}}]}},
            {"prompt_contains":"level2","emit":{"tool_calls":[{"id":"g2","name":"spawn_agent","arguments":{"description":"too deep","prompt":"level3","agent":"general"}}]}},
            {"prompt_contains":"level2","expect":{"last_tool_result_contains":"not allowed to spawn"},"emit":{"text":"deep done","stop_reason":"end_turn"}},
            {"prompt_contains":"level1","expect":{"last_tool_result_contains":"deep done"},"emit":{"text":"level1 done","stop_reason":"end_turn"}}
        ]}"#,
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let manager = manager_for(&tmp, &config_path, &scenario);
        let outcome = manager
            .spawn(
                SpawnRequest {
                    description: "level1".into(),
                    prompt: "level1".into(),
                    profile: "general".into(),
                    model: None,
                    thinking: None,
                    isolation: Isolation::Shared,
                    background: false,
                    apply: false,
                    context_files: Vec::new(),
                },
                &tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();
        let result = outcome.result.unwrap();
        assert_eq!(result.status, "completed", "{result:?}");
        assert_eq!(result.text, "level1 done");
    });
    unsafe {
        std::env::remove_var("HARSNAKE_CONFIG");
        std::env::remove_var("HARSNAKE_MOCK_SCENARIO");
        std::env::remove_var("HARSNAKE_AUTH_FILE");
    }
}

#[test]
#[serial]
fn cancelling_a_subagent_does_not_cancel_the_manager() {
    let tmp = TempDir::new().unwrap();
    let config_path = write_config(tmp.path(), 128000, 8192, 8192);
    let scenario = write_scenario(
        tmp.path(),
        r#"{"chunk_delay_ms":1000,"steps":[
            {"prompt_contains":"hold","emit":{"text":"slow","stop_reason":"end_turn"}}
        ]}"#,
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let manager = manager_for(&tmp, &config_path, &scenario);
        let outcome = manager
            .spawn(
                SpawnRequest {
                    description: "hold".into(),
                    prompt: "hold".into(),
                    profile: "explore".into(),
                    model: None,
                    thinking: None,
                    isolation: Isolation::ReadOnly,
                    background: true,
                    apply: false,
                    context_files: Vec::new(),
                },
                &tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();
        manager.cancel(&outcome.agent_id).await.unwrap();
        let result = manager
            .wait(&outcome.agent_id, Some(std::time::Duration::from_secs(5)))
            .await
            .unwrap();
        assert_ne!(result.status, "running");
        let status = manager.status(&outcome.agent_id).await.unwrap();
        assert_ne!(status["status"], "running");
    });
    unsafe {
        std::env::remove_var("HARSNAKE_CONFIG");
        std::env::remove_var("HARSNAKE_MOCK_SCENARIO");
        std::env::remove_var("HARSNAKE_AUTH_FILE");
    }
}
