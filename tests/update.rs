use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::thread;

use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

fn build_archive(version: &str) -> (Vec<u8>, String) {
    let script = format!("#!/bin/sh\necho \"fake {version}\"\n");
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    let mut builder = tar::Builder::new(&mut encoder);
    let mut header = tar::Header::new_gnu();
    header.set_path("harsnake").unwrap();
    header.set_size(script.len() as u64);
    header.set_mode(0o755);
    header.set_cksum();
    builder.append(&header, script.as_bytes()).unwrap();
    builder.finish().unwrap();
    drop(builder);
    let bytes = encoder.finish().unwrap();
    let hash = format!("{:x}", Sha256::digest(&bytes));
    (bytes, hash)
}

fn serve(listener: TcpListener, api_json: String, asset: Vec<u8>, checksums: String) {
    let state = Arc::new((api_json, asset, checksums));
    thread::spawn(move || {
        for _ in 0..16 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 4096];
            let mut headers_end = None;
            let mut content_length = 0usize;
            while headers_end.is_none() || buffer.len() < headers_end.unwrap() + 4 + content_length
            {
                let n = match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(_) => break,
                };
                buffer.extend_from_slice(&chunk[..n]);
                if headers_end.is_none() {
                    headers_end = buffer.windows(4).position(|w| w == b"\r\n\r\n");
                    if let Some(pos) = headers_end {
                        let headers = String::from_utf8_lossy(&buffer[..pos]).to_lowercase();
                        content_length = headers
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                    }
                }
            }
            let request = String::from_utf8_lossy(&buffer);
            let path = request
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/");
            let body: Vec<u8> = if path == "/latest" {
                state.0.clone().into_bytes()
            } else if path == "/SHA256SUMS" {
                state.2.clone().into_bytes()
            } else if path.starts_with("/asset") {
                state.1.clone()
            } else {
                b"not found".to_vec()
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(&body);
        }
    });
}

fn cli(dir: &Path, target: &Path, api: &str) -> std::process::Command {
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_harsnake"));
    cmd.current_dir(dir)
        .env("HOME", dir)
        .env("HARSNAKE_RELEASES_URL", api)
        .env("HARSNAKE_SELF_UPDATE_TARGET", target)
        .env("HARSNAKE_LOG", "error");
    cmd
}

#[test]
fn check_update_and_rollback() {
    let tmp = TempDir::new().unwrap();
    let (asset, hash) = build_archive("1.1.1");
    let asset_name = format!(
        "harsnake-v1.1.1-{}.tar.gz",
        if cfg!(target_arch = "aarch64") {
            "aarch64-unknown-linux-gnu"
        } else {
            "x86_64-unknown-linux-gnu"
        }
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    serve(
        listener,
        serde_json::json!({
            "tag_name": "v1.1.1",
            "prerelease": false,
            "html_url": "https://example.test/release",
            "assets": [
                {"name": asset_name, "browser_download_url": format!("http://127.0.0.1:{port}/asset")},
                {"name": "SHA256SUMS", "browser_download_url": format!("http://127.0.0.1:{port}/SHA256SUMS")}
            ]
        })
        .to_string(),
        asset,
        format!("{hash}  {asset_name}\n"),
    );

    let target = tmp.path().join("harsnake");
    std::fs::write(&target, "old").unwrap();
    let api = format!("http://127.0.0.1:{port}/latest");

    let output = cli(tmp.path(), &target, &api)
        .args(["self-update", "--check", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["latest"], "1.1.1");
    assert_eq!(value["update_available"], true);

    let output = cli(tmp.path(), &target, &api)
        .args(["self-update", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        std::fs::read_to_string(&target)
            .unwrap()
            .contains("fake 1.1.1")
    );
    assert!(target.with_extension("old").exists());

    let output = cli(tmp.path(), &target, &api)
        .args(["self-update", "--rollback"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
}

#[test]
fn checksum_failure_keeps_current_binary() {
    let tmp = TempDir::new().unwrap();
    let (asset, _) = build_archive("1.1.1");
    let asset_name = format!(
        "harsnake-v1.1.1-{}.tar.gz",
        if cfg!(target_arch = "aarch64") {
            "aarch64-unknown-linux-gnu"
        } else {
            "x86_64-unknown-linux-gnu"
        }
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    serve(
        listener,
        serde_json::json!({
            "tag_name": "v1.1.1",
            "prerelease": false,
            "html_url": "https://example.test/release",
            "assets": [
                {"name": asset_name, "browser_download_url": format!("http://127.0.0.1:{port}/asset")},
                {"name": "SHA256SUMS", "browser_download_url": format!("http://127.0.0.1:{port}/SHA256SUMS")}
            ]
        })
        .to_string(),
        asset,
        format!("0000000000000000000000000000000000000000000000000000000000000000  {asset_name}\n"),
    );
    let target = tmp.path().join("harsnake");
    std::fs::write(&target, "old").unwrap();
    let api = format!("http://127.0.0.1:{port}/latest");
    let output = cli(tmp.path(), &target, &api)
        .args(["self-update"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
}
