use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::Deserialize;
use serde_json::json;
use walkdir::WalkDir;

use crate::config::SkillsConfig;
use crate::providers::ToolSpec;

#[derive(Debug, Clone)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    pub dir: PathBuf,
    pub source: String,
    pub model_invocable: bool,
}

#[derive(Debug, Clone)]
pub struct SkippedSkill {
    pub name: String,
    pub path: PathBuf,
    pub reason: String,
    pub invalid: bool,
}

#[derive(Debug, Clone)]
pub struct SkillRegistry {
    skills: Vec<Skill>,
    skipped: Vec<SkippedSkill>,
    by_name: HashMap<String, usize>,
    roots: Vec<PathBuf>,
    max_metadata_tokens: u64,
}

#[derive(Debug, Deserialize)]
struct Frontmatter {
    name: String,
    description: String,
    #[serde(default, rename = "disable-model-invocation")]
    disable_model_invocation: bool,
}

impl SkillRegistry {
    pub fn discover(config: &SkillsConfig, cwd: &Path) -> Result<Self> {
        if !config.enabled {
            return Ok(Self::empty(config));
        }
        let mut roots: Vec<(PathBuf, String)> = Vec::new();
        // Project roots: cwd and ancestors up to the git repository root.
        let repo_root = find_git_root(cwd);
        let mut current = Some(cwd.to_path_buf());
        while let Some(dir) = current {
            roots.push((dir.join(".agents").join("skills"), "project".to_string()));
            if let Some(root) = &repo_root {
                if &dir == root {
                    break;
                }
            }
            if repo_root.is_none() {
                break;
            }
            current = dir.parent().map(Path::to_path_buf);
        }
        // User root.
        if let Some(home) = dirs::home_dir() {
            roots.push((home.join(".agents").join("skills"), "user".to_string()));
        }
        // Explicit paths.
        for path in &config.paths {
            let expanded = expand_tilde(path);
            roots.push((expanded, "extra".to_string()));
        }

        let mut seen_dirs = HashSet::new();
        let mut by_name: HashMap<String, usize> = HashMap::new();
        let mut skills: Vec<Skill> = Vec::new();
        let mut skipped: Vec<SkippedSkill> = Vec::new();
        'roots: for (root, source) in roots {
            if !root.is_dir() {
                continue;
            }
            let root_canon = root.canonicalize().unwrap_or(root.clone());
            for entry in WalkDir::new(&root)
                .max_depth(8)
                .follow_links(false)
                .into_iter()
                .filter_entry(|e| {
                    let name = e.file_name().to_string_lossy();
                    !matches!(name.as_ref(), ".git" | "node_modules" | "target")
                })
                .flatten()
            {
                if !entry.file_type().is_file() || entry.file_name() != "SKILL.md" {
                    continue;
                }
                let path = entry.path().to_path_buf();
                let dir = path.parent().unwrap_or(&root).to_path_buf();
                let canonical = dir.canonicalize().unwrap_or(dir.clone());
                if !canonical.starts_with(&root_canon) {
                    tracing::warn!(path = %path.display(), "skill escapes its root; skipping");
                    continue;
                }
                if !seen_dirs.insert(canonical.clone()) {
                    continue;
                }
                match parse_skill(&path, &dir, &source) {
                    Ok(skill) => {
                        if let Some(existing) = by_name.get(&skill.name) {
                            tracing::warn!(
                                name = %skill.name,
                                first = %skills[*existing].path.display(),
                                ignored = %skill.path.display(),
                                "duplicate skill name; keeping first"
                            );
                            skipped.push(SkippedSkill {
                                name: skill.name.clone(),
                                path: skill.path.clone(),
                                reason: "duplicate name".into(),
                                invalid: false,
                            });
                            continue;
                        }
                        if skills.len() >= config.max_skills {
                            tracing::warn!(name = %skill.name, "skill limit reached; skipping");
                            skipped.push(SkippedSkill {
                                name: skill.name.clone(),
                                path: skill.path.clone(),
                                reason: "skill limit reached".into(),
                                invalid: false,
                            });
                            continue;
                        }
                        by_name.insert(skill.name.clone(), skills.len());
                        skills.push(skill);
                    }
                    Err(e) => {
                        tracing::warn!(path = %path.display(), error = %e, "invalid skill; skipping");
                        skipped.push(SkippedSkill {
                            name: dir
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("<invalid>")
                                .to_string(),
                            path: path.clone(),
                            reason: e.to_string(),
                            invalid: true,
                        });
                    }
                }
                if skills.len() >= config.max_skills {
                    // Keep scanning for warnings? Stop early for performance.
                    break 'roots;
                }
            }
        }
        let mut roots = Vec::new();
        for skill in &skills {
            if !roots.contains(&skill.dir) {
                roots.push(skill.dir.clone());
            }
        }
        Ok(Self {
            skills,
            skipped,
            by_name,
            roots,
            max_metadata_tokens: config.max_metadata_tokens,
        })
    }

    fn empty(config: &SkillsConfig) -> Self {
        Self {
            skills: Vec::new(),
            skipped: Vec::new(),
            by_name: HashMap::new(),
            roots: Vec::new(),
            max_metadata_tokens: config.max_metadata_tokens,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.skills.is_empty()
    }

    pub fn skills(&self) -> &[Skill] {
        &self.skills
    }

    pub fn skipped(&self) -> &[SkippedSkill] {
        &self.skipped
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    pub fn find(&self, name: &str) -> Option<&Skill> {
        self.by_name.get(name).map(|idx| &self.skills[*idx])
    }

    pub fn metadata_prompt(&self) -> String {
        let invocable: Vec<&Skill> = self.skills.iter().filter(|s| s.model_invocable).collect();
        if invocable.is_empty() {
            return String::new();
        }
        let mut out = String::from(
            "\n\n## Available skills\nCall the `skill` tool with a skill name when a task matches its description. Do not guess skill contents.\n",
        );
        let mut used = (out.len() / 4) as u64;
        let mut descriptions = true;
        for skill in invocable {
            let full = format!(
                "- {}: {} (path: {})\n",
                skill.name,
                skill.description,
                skill.dir.display()
            );
            let short = format!("- {} (path: {})\n", skill.name, skill.dir.display());
            if descriptions && used + (full.len() / 4) as u64 <= self.max_metadata_tokens {
                used += (full.len() / 4) as u64;
                out.push_str(&full);
            } else {
                descriptions = false;
                out.push_str(&short);
            }
        }
        out
    }

    pub fn tool_spec(&self) -> Option<ToolSpec> {
        if self.skills.iter().any(|s| s.model_invocable) {
            Some(ToolSpec {
                name: "skill".into(),
                description: "Load the full instructions for an available skill by name. Use this when a task matches a skill description.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {"name": {"type": "string"}},
                    "required": ["name"]
                }),
            })
        } else {
            None
        }
    }

    pub fn load(&self, name: &str) -> Result<(String, PathBuf), String> {
        let Some(skill) = self.find(name) else {
            let names = self
                .skills
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!("unknown skill '{name}'. Available: {names}"));
        };
        if !skill.model_invocable {
            return Err(format!(
                "skill '{}' is not model-invocable; use /skill:{}",
                name, name
            ));
        }
        let bytes = std::fs::read(&skill.path)
            .map_err(|e| format!("cannot read {}: {e}", skill.path.display()))?;
        if bytes.len() > 256 * 1024 {
            return Err(format!(
                "skill '{}' is larger than 256 KiB; read it directly at {}",
                name,
                skill.path.display()
            ));
        }
        let text = String::from_utf8_lossy(&bytes).to_string();
        Ok((text, skill.dir.clone()))
    }

    pub fn load_explicit(&self, name: &str) -> Result<(String, PathBuf), String> {
        let Some(skill) = self.find(name) else {
            return Err(format!("unknown skill '{name}'"));
        };
        let bytes = std::fs::read(&skill.path)
            .map_err(|e| format!("cannot read {}: {e}", skill.path.display()))?;
        if bytes.len() > 256 * 1024 {
            return Err(format!("skill '{}' exceeds 256 KiB", name));
        }
        Ok((
            String::from_utf8_lossy(&bytes).to_string(),
            skill.dir.clone(),
        ))
    }

    pub fn command_names(&self) -> Vec<String> {
        self.skills
            .iter()
            .map(|s| format!("skill:{}", s.name))
            .collect()
    }
}

fn parse_skill(path: &Path, dir: &Path, source: &str) -> Result<Skill> {
    let text = std::fs::read_to_string(path)?;
    let (front, _) = split_frontmatter(&text)?;
    let fm: Frontmatter = serde_yaml::from_str(front)?;
    if fm.name.is_empty() || fm.name.len() > 64 {
        anyhow::bail!("name must be 1-64 characters");
    }
    if !valid_name(&fm.name) {
        anyhow::bail!("name must use lowercase letters, digits and single hyphens");
    }
    if fm.description.is_empty() || fm.description.chars().count() > 1024 {
        anyhow::bail!("description must be 1-1024 characters");
    }
    if path.file_name().and_then(|n| n.to_str()) != Some("SKILL.md") {
        anyhow::bail!("missing SKILL.md");
    }
    if dir.file_name().and_then(|n| n.to_str()) != Some(fm.name.as_str()) {
        tracing::warn!(skill = %fm.name, dir = %dir.display(), "skill name does not match directory name");
    }
    Ok(Skill {
        name: fm.name,
        description: fm.description,
        path: path.to_path_buf(),
        dir: dir.to_path_buf(),
        source: source.to_string(),
        model_invocable: !fm.disable_model_invocation,
    })
}

fn split_frontmatter(text: &str) -> Result<(&str, &str)> {
    let rest = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
        .ok_or_else(|| anyhow::anyhow!("missing YAML frontmatter"))?;
    let end = rest
        .find("\n---")
        .ok_or_else(|| anyhow::anyhow!("unterminated YAML frontmatter"))?;
    let front = &rest[..end];
    let body = rest[end + 4..].trim_start_matches(['\r', '\n']);
    Ok((front, body))
}

fn valid_name(name: &str) -> bool {
    if name.starts_with('-') || name.ends_with('-') || name.contains("--") {
        return false;
    }
    name.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn find_git_root(cwd: &Path) -> Option<PathBuf> {
    let mut current = cwd.canonicalize().ok()?;
    loop {
        if current.join(".git").exists() {
            return Some(current);
        }
        if !current.pop() {
            return None;
        }
    }
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(path)
}
