use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::thread;

use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

fn archive(version: &str) -> (Vec<u8>, String) {
    let script = format!("#!/bin/sh\necho \"harsnake {version}\"\n");
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    let mut builder = tar::Builder::new(&mut encoder);
    for (name, data, mode) in [
        ("harsnake", script.as_bytes(), 0o755),
        (
            "harsnake.toml.example",
            b"default_model = \"mock\"\n" as &[u8],
            0o644,
        ),
    ] {
        let mut header = tar::Header::new_gnu();
        header.set_path(name).unwrap();
        header.set_size(data.len() as u64);
        header.set_mode(mode);
        header.set_cksum();
        builder.append(&header, data).unwrap();
    }
    builder.finish().unwrap();
    drop(builder);
    let bytes = encoder.finish().unwrap();
    let hash = format!("{:x}", Sha256::digest(&bytes));
    (bytes, hash)
}

fn serve(listener: TcpListener, asset_name: String, asset: Vec<u8>, hash: String) {
    let state = Arc::new((asset_name, asset, hash));
    thread::spawn(move || {
        for _ in 0..16 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 4096];
            let _ = stream.read(&mut chunk);
            buffer.extend_from_slice(&chunk);
            let request = String::from_utf8_lossy(&buffer);
            let path = request
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/");
            let body = if path.ends_with(".tar.gz") {
                state.1.clone()
            } else if path.ends_with("SHA256SUMS") {
                format!("{}  {}\n", state.2, state.0).into_bytes()
            } else {
                b"not found".to_vec()
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(&body);
        }
    });
}

fn target() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        _ => panic!("unsupported test platform"),
    }
}

fn install(dir: &Path, base: &str, extra: &[&str]) -> std::process::Output {
    let mut path = format!(
        "{}:{}",
        dir.join("fake-bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    path = format!("{}:{}", dir.join("bin").display(), path);
    let mut cmd = std::process::Command::new("sh");
    cmd.arg(format!("{}/scripts/install.sh", env!("CARGO_MANIFEST_DIR")))
        .arg("--version")
        .arg("9.9.9")
        .arg("--dir")
        .arg(dir.join("bin"))
        .current_dir(dir)
        .env("HOME", dir)
        .env("PATH", path)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .env("HARSNAKE_DOWNLOAD_BASE", base)
        .env("PASEO_HOME", dir.join("paseo"));
    for arg in extra {
        cmd.arg(arg);
    }
    cmd.output().unwrap()
}

#[test]
fn install_binary_config_and_paseo_provider() {
    let tmp = TempDir::new().unwrap();
    let asset_name = format!("harsnake-v9.9.9-{}.tar.gz", target());
    let (asset, hash) = archive("9.9.9");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    serve(listener, asset_name, asset, hash);
    let base = format!("http://127.0.0.1:{port}");

    let fake_bin = tmp.path().join("fake-bin");
    std::fs::create_dir_all(&fake_bin).unwrap();
    let fake_paseo = fake_bin.join("paseo");
    std::fs::write(&fake_paseo, "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake_paseo, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let output = install(tmp.path(), &base, &["--paseo"]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = tmp.path().join("bin/harsnake");
    assert!(binary.is_file());
    assert!(tmp.path().join("config/harsnake/config.toml").is_file());
    assert!(tmp.path().join("data/harsnake/install.json").is_file());
    let marker = std::fs::read_to_string(tmp.path().join("data/harsnake/install.json")).unwrap();
    assert!(marker.contains("\"version\": \"9.9.9\""));
    assert!(marker.contains("\"paseo_provider\": true"));
    let paseo_config = std::fs::read_to_string(tmp.path().join("paseo/config.json")).unwrap();
    assert!(paseo_config.contains("\"harsnake\""));
    assert!(paseo_config.contains("acp"));
}

#[test]
fn dry_run_writes_nothing() {
    let tmp = TempDir::new().unwrap();
    let output = install(tmp.path(), "http://127.0.0.1:1", &["--dry-run"]);
    assert!(output.status.success());
    assert!(!tmp.path().join("bin/harsnake").exists());
}
