use std::fs;

use harsnake::config::Config;
use serial_test::serial;
use tempfile::TempDir;

fn config_text(default_model: &str, model_id: &str) -> String {
    format!(
        r#"default_model = "{default_model}"
default_thinking = "off"

[providers.mock]
kind = "mock"
base_url = "mock://local"

[[models]]
id = "{model_id}"
provider = "mock"
model = "{model_id}"
context_window = 128000
max_output_tokens = 2048
thinking = ["off"]

[compaction]
enabled = true
reserve_tokens = 8192
keep_recent_tokens = 8192
"#
    )
}

#[test]
#[serial]
fn project_config_overrides_user_config() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let project = tmp.path().join("project");
    fs::create_dir_all(home.join(".config/harsnake")).unwrap();
    fs::create_dir_all(&project).unwrap();
    fs::write(
        home.join(".config/harsnake/config.toml"),
        config_text("global", "global"),
    )
    .unwrap();
    fs::write(
        project.join("harsnake.toml"),
        config_text("project", "project"),
    )
    .unwrap();

    let old_home = std::env::var("HOME").ok();
    let old_explicit = std::env::var("HARSNAKE_CONFIG").ok();
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::remove_var("HARSNAKE_CONFIG");
    }
    let cfg = Config::load(&project).unwrap();
    unsafe {
        match old_home {
            Some(value) => std::env::set_var("HOME", value),
            None => std::env::remove_var("HOME"),
        }
        if let Some(value) = old_explicit {
            std::env::set_var("HARSNAKE_CONFIG", value);
        }
    }
    assert_eq!(cfg.default_model, "mock/project");
    assert!(cfg.model("project").is_some());
}
