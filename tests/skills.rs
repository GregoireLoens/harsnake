use std::fs;
use std::path::Path;

use harsnake::config::SkillsConfig;
use harsnake::skills::SkillRegistry;
use serial_test::serial;
use tempfile::TempDir;

fn skill(root: &Path, name: &str, description: &str, body: &str) {
    let dir = root.join(".agents").join("skills").join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: {description}\n---\n{body}\n"),
    )
    .unwrap();
}

#[test]
#[serial]
fn discovers_project_and_user_skills() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("project");
    fs::create_dir_all(&project).unwrap();
    skill(tmp.path(), "user-skill", "User skill", "USER");
    skill(&project, "project-skill", "Project skill", "PROJECT");
    let old_home = std::env::var("HOME").ok();
    unsafe { std::env::set_var("HOME", tmp.path()) };
    let registry = SkillRegistry::discover(&SkillsConfig::default(), &project).unwrap();
    if let Some(old) = old_home {
        unsafe { std::env::set_var("HOME", old) };
    } else {
        unsafe { std::env::remove_var("HOME") };
    }
    assert!(registry.find("project-skill").is_some());
    assert!(registry.find("user-skill").is_some());
    let prompt = registry.metadata_prompt();
    assert!(prompt.contains("Project skill"));
    assert!(prompt.contains("User skill"));
}

#[test]
#[serial]
fn project_wins_name_collision() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("project");
    fs::create_dir_all(&project).unwrap();
    skill(tmp.path(), "same", "User version", "USER");
    skill(&project, "same", "Project version", "PROJECT");
    let old_home = std::env::var("HOME").ok();
    unsafe { std::env::set_var("HOME", tmp.path()) };
    let registry = SkillRegistry::discover(&SkillsConfig::default(), &project).unwrap();
    if let Some(old) = old_home {
        unsafe { std::env::set_var("HOME", old) };
    } else {
        unsafe { std::env::remove_var("HOME") };
    }
    let found = registry.find("same").unwrap();
    assert_eq!(found.description, "Project version");
}

#[test]
#[serial]
fn invalid_skill_is_skipped() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("project");
    fs::create_dir_all(&project).unwrap();
    let dir = project.join(".agents/skills/bad");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        "---\nname: Bad_Name\ndescription: nope\n---\n",
    )
    .unwrap();
    let old_home = std::env::var("HOME").ok();
    unsafe { std::env::set_var("HOME", tmp.path()) };
    let registry = SkillRegistry::discover(&SkillsConfig::default(), &project).unwrap();
    if let Some(old) = old_home {
        unsafe { std::env::set_var("HOME", old) };
    } else {
        unsafe { std::env::remove_var("HOME") };
    }
    assert!(registry.find("Bad_Name").is_none());
}

#[test]
#[serial]
fn disable_model_invocation() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("project");
    fs::create_dir_all(&project).unwrap();
    let dir = project.join(".agents/skills/manual");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        "---\nname: manual\ndescription: Manual only\ndisable-model-invocation: true\n---\nMANUAL\n",
    )
    .unwrap();
    let old_home = std::env::var("HOME").ok();
    unsafe { std::env::set_var("HOME", tmp.path()) };
    let registry = SkillRegistry::discover(&SkillsConfig::default(), &project).unwrap();
    if let Some(old) = old_home {
        unsafe { std::env::set_var("HOME", old) };
    } else {
        unsafe { std::env::remove_var("HOME") };
    }
    let skill = registry.find("manual").unwrap();
    assert!(!skill.model_invocable);
    assert!(!registry.metadata_prompt().contains("Manual only"));
    assert!(registry.load("manual").is_err());
    assert!(registry.load_explicit("manual").is_ok());
}
