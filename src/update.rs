use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use flate2::read::GzDecoder;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const DEFAULT_API: &str = "https://api.github.com/repos/GregoireLoens/harsnake/releases/latest";

#[derive(Debug, Clone)]
pub struct UpdateOptions {
    pub check: bool,
    pub json: bool,
    pub version: Option<String>,
    pub rollback: bool,
    pub force: bool,
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

pub async fn run(options: UpdateOptions) -> Result<i32> {
    if options.rollback {
        return rollback();
    }
    let release = fetch_release(options.version.as_deref()).await?;
    if release.prerelease {
        bail!("refusing to install a prerelease; channel is stable");
    }
    let latest = release.tag_name.trim_start_matches('v').to_string();
    let current = env!("CARGO_PKG_VERSION").to_string();
    let update_available = version_tuple(&latest) > version_tuple(&current);
    let asset_name = asset_name(&latest)?;
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == asset_name)
        .ok_or_else(|| anyhow::anyhow!("release asset '{}' not found", asset_name))?;

    if options.check {
        let release_url = release.html_url.clone().unwrap_or_default();
        if options.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "current": current,
                    "latest": latest,
                    "channel": "stable",
                    "update_available": update_available,
                    "release_url": release_url,
                    "notes_url": release_url,
                    "asset": asset_name
                }))?
            );
            return Ok(0);
        }
        if update_available {
            println!("Harsnake {latest} is available (current: {current}).");
            println!("Run: harsnake self-update");
            return Ok(10);
        }
        println!("Harsnake is up to date ({current}, stable).");
        return Ok(0);
    }

    if !update_available && !options.force {
        if options.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "status": "current",
                    "version": current,
                    "channel": "stable"
                }))?
            );
        } else {
            println!("Harsnake is up to date ({current}, stable).");
        }
        return Ok(0);
    }

    let bytes = download_verified(&release, &asset.name, &asset.browser_download_url).await?;
    let binary = extract_binary(&bytes).context("extracting harsnake binary")?;
    let target = update_target()?;
    install_binary(&binary, &target)?;
    write_marker(&latest)?;

    if options.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "status": "updated",
                "from": current,
                "to": latest,
                "channel": "stable",
                "path": target.display().to_string()
            }))?
        );
    } else {
        println!(
            "Harsnake updated: {current} -> {latest} ({})",
            target.display()
        );
    }
    Ok(0)
}

async fn fetch_release(version: Option<&str>) -> Result<Release> {
    let url = if let Ok(explicit) = std::env::var("HARSNAKE_RELEASES_URL") {
        if !explicit.is_empty() {
            explicit
        } else {
            default_release_url(version)
        }
    } else {
        default_release_url(version)
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()?;
    let response = client
        .get(&url)
        .header("user-agent", "harsnake-self-update")
        .header("accept", "application/vnd.github+json")
        .send()
        .await
        .with_context(|| format!("checking release at {url}"))?;
    if !response.status().is_success() {
        bail!("release check failed: HTTP {}", response.status());
    }
    response
        .json::<Release>()
        .await
        .context("parsing release metadata")
}

fn default_release_url(version: Option<&str>) -> String {
    match version {
        Some(version) => {
            let version = version.trim_start_matches('v');
            format!("https://api.github.com/repos/GregoireLoens/harsnake/releases/tags/v{version}")
        }
        None => DEFAULT_API.to_string(),
    }
}

async fn download_verified(
    release: &Release,
    asset_name: &str,
    asset_url: &str,
) -> Result<Vec<u8>> {
    let checksums = release
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS")
        .ok_or_else(|| anyhow::anyhow!("SHA256SUMS not found in release"))?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()?;
    let checksum_text = client
        .get(&checksums.browser_download_url)
        .header("user-agent", "harsnake-self-update")
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let expected = checksum_text
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            let hash = parts.next()?;
            let name = parts.next()?.trim_start_matches('*');
            (name == asset_name).then_some(hash.to_string())
        })
        .ok_or_else(|| anyhow::anyhow!("checksum for {asset_name} not found"))?;

    let response = client
        .get(asset_url)
        .header("user-agent", "harsnake-self-update")
        .send()
        .await?
        .error_for_status()?;
    if let Some(size) = response.content_length() {
        if size > 100 * 1024 * 1024 {
            bail!("release asset is too large ({size} bytes)");
        }
    }
    let bytes = response.bytes().await?;
    let actual = format!("{:x}", Sha256::digest(&bytes));
    if actual != expected.to_lowercase() {
        bail!("checksum mismatch for {asset_name}: expected {expected}, got {actual}");
    }
    Ok(bytes.to_vec())
}

fn extract_binary(bytes: &[u8]) -> Result<Vec<u8>> {
    let decoder = GzDecoder::new(Cursor::new(bytes));
    let mut archive = tar::Archive::new(decoder);
    for entry in archive.entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path()?.to_path_buf();
        if path.file_name().and_then(|n| n.to_str()) == Some("harsnake") {
            let mut binary = Vec::new();
            entry.read_to_end(&mut binary)?;
            return Ok(binary);
        }
    }
    bail!("harsnake binary not found in archive")
}

fn update_target() -> Result<PathBuf> {
    if let Ok(path) = std::env::var("HARSNAKE_SELF_UPDATE_TARGET") {
        if !path.is_empty() {
            return Ok(PathBuf::from(path));
        }
    }
    std::env::current_exe().context("resolving current executable")
}

fn install_binary(binary: &[u8], target: &Path) -> Result<()> {
    let parent = target
        .parent()
        .ok_or_else(|| anyhow::anyhow!("invalid install path {}", target.display()))?;
    std::fs::create_dir_all(parent)?;
    let temp = parent.join(format!(".harsnake-new-{}", ulid::Ulid::new()));
    std::fs::write(&temp, binary)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&temp)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&temp, perms)?;
    }
    let backup = target.with_extension("old");
    if target.exists() {
        let _ = std::fs::remove_file(&backup);
        std::fs::rename(target, &backup)
            .with_context(|| format!("backing up {} to {}", target.display(), backup.display()))?;
    }
    if let Err(error) = std::fs::rename(&temp, target) {
        let _ = std::fs::rename(&backup, target);
        let _ = std::fs::remove_file(&temp);
        return Err(error).with_context(|| format!("installing {}", target.display()));
    }
    Ok(())
}

fn rollback() -> Result<i32> {
    let target = update_target()?;
    let backup = target.with_extension("old");
    if !backup.is_file() {
        bail!("no rollback binary at {}", backup.display());
    }
    let temp = target.with_extension(format!("restore-{}", ulid::Ulid::new()));
    std::fs::copy(&backup, &temp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&temp)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&temp, perms)?;
    }
    if target.exists() {
        std::fs::remove_file(&target)?;
    }
    std::fs::rename(&temp, &target)?;
    println!("Rolled back {}", target.display());
    Ok(0)
}

fn marker_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("harsnake")
        .join("install.json")
}

fn read_marker() -> Result<Value> {
    let path = marker_path();
    if !path.is_file() {
        return Ok(json!({}));
    }
    Ok(serde_json::from_str(&std::fs::read_to_string(&path)?)?)
}

fn write_marker(version: &str) -> Result<()> {
    let path = marker_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut marker = read_marker()?;
    marker["version"] = json!(version);
    marker["channel"] = json!("stable");
    marker["updated_at"] = json!(
        time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default()
    );
    let mut file = std::fs::File::create(&path)?;
    file.write_all(serde_json::to_string_pretty(&marker)?.as_bytes())?;
    Ok(())
}

fn asset_name(version: &str) -> Result<String> {
    let target = target_triple()?;
    Ok(format!("harsnake-v{version}-{target}.tar.gz"))
}

fn target_triple() -> Result<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Ok("x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") => Ok("aarch64-unknown-linux-gnu"),
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        (os, arch) => bail!("unsupported platform for self-update: {os}/{arch}"),
    }
}

fn version_tuple(version: &str) -> (u64, u64, u64) {
    let version = version.trim_start_matches('v');
    let mut parts = version.split(|c: char| !c.is_ascii_digit());
    let major = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    (major, minor, patch)
}
