use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use serde::Serialize;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize)]
pub struct WorktreeInfo {
    pub path: String,
    pub branch: String,
    pub base_commit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diffstat: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Worktree {
    pub repo_root: PathBuf,
    pub info: WorktreeInfo,
}

pub async fn repo_root(root: &Path) -> Result<PathBuf> {
    let output = git(root, &["rev-parse", "--show-toplevel"]).await?;
    let path = output.trim();
    if path.is_empty() {
        bail!("{} is not inside a git repository", root.display());
    }
    Ok(PathBuf::from(path))
}

pub async fn create(root: &Path, id: &str) -> Result<Worktree> {
    let repo_root = repo_root(root).await?;
    let base_commit = git(&repo_root, &["rev-parse", "HEAD"])
        .await?
        .trim()
        .to_string();
    if base_commit.is_empty() {
        bail!("cannot resolve git HEAD for {}", repo_root.display());
    }
    let branch = format!("harsnake/subagent-{id}");
    let repo_name = repo_root
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "repo".into())
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect::<String>();
    let path = worktree_root()?.join(format!("{repo_name}-{id}"));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if path.exists() {
        bail!("worktree path {} already exists", path.display());
    }
    git(
        &repo_root,
        &[
            "worktree",
            "add",
            "-b",
            &branch,
            path.to_string_lossy().as_ref(),
            &base_commit,
        ],
    )
    .await?;
    Ok(Worktree {
        repo_root,
        info: WorktreeInfo {
            path: path.display().to_string(),
            branch,
            base_commit,
            commit: None,
            diffstat: None,
        },
    })
}

pub fn worktree_root() -> Result<PathBuf> {
    if let Ok(dir) = std::env::var("HARSNAKE_WORKTREE_DIR") {
        if !dir.is_empty() {
            return Ok(PathBuf::from(dir));
        }
    }
    if let Ok(dir) = std::env::var("HARSNAKE_CACHE_DIR") {
        if !dir.is_empty() {
            return Ok(PathBuf::from(dir).join("worktrees"));
        }
    }
    let dir = dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("harsnake")
        .join("worktrees");
    Ok(dir)
}

pub async fn commit_if_changed(worktree: &mut Worktree, id: &str) -> Result<bool> {
    let status = git(Path::new(&worktree.info.path), &["status", "--porcelain"]).await?;
    if status.trim().is_empty() {
        return Ok(false);
    }
    git(Path::new(&worktree.info.path), &["add", "-A"]).await?;
    git(
        Path::new(&worktree.info.path),
        &[
            "-c",
            "user.name=Harsnake",
            "-c",
            "user.email=harsnake@localhost",
            "commit",
            "-m",
            &format!("harsnake subagent {id}"),
        ],
    )
    .await?;
    let commit = git(Path::new(&worktree.info.path), &["rev-parse", "HEAD"])
        .await?
        .trim()
        .to_string();
    worktree.info.commit = Some(commit);
    worktree.info.diffstat = Some(
        git(
            Path::new(&worktree.info.path),
            &["diff", "--stat", &worktree.info.base_commit],
        )
        .await?
        .trim_end()
        .to_string(),
    );
    Ok(true)
}

pub async fn is_dirty(worktree: &Worktree) -> Result<bool> {
    let status = git(Path::new(&worktree.info.path), &["status", "--porcelain"]).await?;
    Ok(!status.trim().is_empty())
}

pub async fn patch(worktree: &Worktree) -> Result<String> {
    let path = Path::new(&worktree.info.path);
    let mut args = vec!["diff", "--binary"];
    if let Some(commit) = &worktree.info.commit {
        // Committed work is included by diffing against the base commit.
        let _ = commit;
    }
    args.push(&worktree.info.base_commit);
    git(path, &args).await
}

pub async fn apply(worktree: &Worktree) -> Result<ApplyOutcome> {
    let diff = patch(worktree).await?;
    if diff.trim().is_empty() {
        return Ok(ApplyOutcome::NoChanges);
    }
    let patch_file = worktree_root()?.join(format!(
        "apply-{}-{}.patch",
        std::process::id(),
        ulid::Ulid::new()
    ));
    std::fs::write(&patch_file, &diff)?;
    let check = git(
        &worktree.repo_root,
        &[
            "apply",
            "--check",
            "--binary",
            patch_file.to_string_lossy().as_ref(),
        ],
    )
    .await;
    if let Err(error) = check {
        let _ = std::fs::remove_file(&patch_file);
        return Ok(ApplyOutcome::Conflict {
            message: format!("{error:#}"),
        });
    }
    let result = git(
        &worktree.repo_root,
        &["apply", "--binary", patch_file.to_string_lossy().as_ref()],
    )
    .await;
    let _ = std::fs::remove_file(&patch_file);
    match result {
        Ok(_) => Ok(ApplyOutcome::Applied),
        Err(error) => Ok(ApplyOutcome::Conflict {
            message: format!("{error:#}"),
        }),
    }
}

#[derive(Debug, Clone)]
pub enum ApplyOutcome {
    Applied,
    NoChanges,
    Conflict { message: String },
}

pub async fn remove(worktree: &Worktree) -> Result<()> {
    let path = &worktree.info.path;
    let _ = git(
        &worktree.repo_root,
        &["worktree", "remove", "--force", path],
    )
    .await;
    let _ = git(
        &worktree.repo_root,
        &["branch", "-D", &worktree.info.branch],
    )
    .await;
    Ok(())
}

pub async fn cleanup_without_changes(worktree: &Worktree) -> Result<bool> {
    if is_dirty(worktree).await? {
        return Ok(false);
    }
    let diff = patch(worktree).await?;
    if !diff.trim().is_empty() {
        return Ok(false);
    }
    remove(worktree).await?;
    Ok(true)
}

async fn git(cwd: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .await
        .with_context(|| format!("running git {}", args.join(" ")))?;
    if !output.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}
