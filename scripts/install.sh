#!/bin/sh
# Harsnake installer. Installs the binary, an example config and optionally
# registers the Paseo provider. No root, no Rust, stable channel only.
set -eu

REPO="${HARSNAKE_REPO:-GregoireLoens/harsnake}"
VERSION=""
INSTALL_DIR="${HARSNAKE_INSTALL_DIR:-$HOME/.local/bin}"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/harsnake"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/harsnake"
WITH_PASEO=0
FORCE=0
DRY_RUN=0
QUIET=0
INSTALL_CONFIG=1
API_URL="${HARSNAKE_RELEASES_URL:-https://api.github.com/repos/$REPO/releases/latest}"
DOWNLOAD_BASE="${HARSNAKE_DOWNLOAD_BASE:-}"

usage() {
  cat <<EOF
Usage: install.sh [options]

Options:
  --version <x.y.z>  Install a specific stable version (default: latest)
  --dir <path>       Install directory (default: ~/.local/bin)
  --paseo            Register the Harsnake provider in Paseo
  --no-config        Do not create harsnake.toml
  --force            Overwrite an existing config
  --dry-run          Print the plan without writing
  --quiet            Less output
  --help             Show this help
EOF
}

log() { [ "$QUIET" -eq 1 ] || printf '%s\n' "$*"; }
die() { printf 'harsnake install: %s\n' "$*" >&2; exit 1; }

while [ $# -gt 0 ]; do
  case "$1" in
    --version) VERSION="${2:-}"; shift 2 ;;
    --dir) INSTALL_DIR="${2:-}"; shift 2 ;;
    --paseo) WITH_PASEO=1; shift ;;
    --no-config) INSTALL_CONFIG=0; shift ;;
    --force) FORCE=1; shift ;;
    --dry-run) DRY_RUN=1; shift ;;
    --quiet) QUIET=1; shift ;;
    --help|-h) usage; exit 0 ;;
    *) die "unknown option: $1" ;;
  esac
done

case "$(uname -s)" in
  Linux) OS=linux ;;
  Darwin) OS=darwin ;;
  *) die "unsupported OS: $(uname -s) (Linux and macOS only)" ;;
esac
case "$(uname -m)" in
  x86_64|amd64) ARCH=x86_64 ;;
  arm64|aarch64) ARCH=aarch64 ;;
  *) die "unsupported architecture: $(uname -m)" ;;
esac
if [ "$OS" = linux ]; then
  TARGET="$ARCH-unknown-linux-gnu"
else
  TARGET="$ARCH-apple-darwin"
fi

if [ -n "$VERSION" ]; then
  TAG="v${VERSION#v}"
else
  TMP_API="$(mktemp)"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL -H 'accept: application/vnd.github+json' "$API_URL" -o "$TMP_API" || die "cannot fetch release metadata"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$TMP_API" "$API_URL" || die "cannot fetch release metadata"
  else
    die "curl or wget is required"
  fi
  TAG="$(sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$TMP_API" | head -n 1)"
  rm -f "$TMP_API"
  [ -n "$TAG" ] || die "cannot determine latest version"
fi
VERSION="${TAG#v}"
ASSET="harsnake-$TAG-$TARGET.tar.gz"
BASE="${DOWNLOAD_BASE:-https://github.com/$REPO/releases/download/$TAG}"

log "Harsnake $VERSION ($TARGET)"
log "  binary: $INSTALL_DIR/harsnake"
log "  config: $CONFIG_DIR/config.toml"

if [ "$DRY_RUN" -eq 1 ]; then
  log "Dry run: no files written."
  exit 0
fi

TMP="$(mktemp -d)"
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT INT TERM

fetch() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$1" -o "$2"
  else
    wget -qO "$2" "$1"
  fi
}

log "Downloading $ASSET"
fetch "$BASE/$ASSET" "$TMP/$ASSET" || die "download failed: $BASE/$ASSET"
fetch "$BASE/SHA256SUMS" "$TMP/SHA256SUMS" || die "checksum download failed"

HASH_LINE="$(grep "  $ASSET\$" "$TMP/SHA256SUMS" || grep " \*$ASSET\$" "$TMP/SHA256SUMS" || true)"
[ -n "$HASH_LINE" ] || die "no checksum for $ASSET"
printf '%s\n' "$HASH_LINE" > "$TMP/$ASSET.sha"
if command -v sha256sum >/dev/null 2>&1; then
  (cd "$TMP" && sha256sum -c "$ASSET.sha") || die "checksum verification failed"
else
  (cd "$TMP" && shasum -a 256 -c "$ASSET.sha") || die "checksum verification failed"
fi

mkdir -p "$TMP/extract"
tar -xzf "$TMP/$ASSET" -C "$TMP/extract"
BINARY="$(find "$TMP/extract" -type f -name harsnake | head -n 1)"
[ -n "$BINARY" ] || die "harsnake binary not found in archive"

mkdir -p "$INSTALL_DIR"
cp "$BINARY" "$INSTALL_DIR/.harsnake.new"
chmod 755 "$INSTALL_DIR/.harsnake.new"
mv "$INSTALL_DIR/.harsnake.new" "$INSTALL_DIR/harsnake"

if [ "$INSTALL_CONFIG" -eq 1 ]; then
  mkdir -p "$CONFIG_DIR"
  if [ ! -f "$CONFIG_DIR/config.toml" ] || [ "$FORCE" -eq 1 ]; then
    EXAMPLE="$(find "$TMP/extract" -type f -name harsnake.toml.example | head -n 1)"
    [ -n "$EXAMPLE" ] || die "harsnake.toml.example not found in archive"
    cp "$EXAMPLE" "$CONFIG_DIR/config.toml"
    chmod 600 "$CONFIG_DIR/config.toml"
    log "Created $CONFIG_DIR/config.toml"
  else
    log "Keeping existing $CONFIG_DIR/config.toml"
  fi
fi

PASEO_CONFIGURED=false
PASEO_FAILED=0
if [ "$WITH_PASEO" -eq 1 ]; then
  if ! command -v paseo >/dev/null 2>&1; then
    log "Paseo not found; skipping provider registration."
    PASEO_FAILED=1
  elif ! command -v python3 >/dev/null 2>&1; then
    log "python3 is required to register the Paseo provider automatically."
    PASEO_FAILED=1
  else
    PASEO_HOME="${PASEO_HOME:-$HOME/.paseo}"
    PASEO_CONFIG="$PASEO_HOME/config.json"
    mkdir -p "$PASEO_HOME"
    python3 - "$PASEO_CONFIG" "$INSTALL_DIR/harsnake" "$CONFIG_DIR/config.toml" <<'PY' || PASEO_FAILED=1
import json, os, shutil, sys, time
path, binary, config = sys.argv[1:4]
data = {}
if os.path.isfile(path):
    with open(path) as f:
        data = json.load(f)
    backup = path + ".harsnake-backup-" + time.strftime("%Y%m%d-%H%M%S")
    shutil.copy2(path, backup)
data.setdefault("agents", {}).setdefault("providers", {})["harsnake"] = {
    "extends": "acp",
    "label": "Harsnake",
    "command": [binary, "acp"],
    "env": {"HARSNAKE_CONFIG": config},
    "enabled": True,
}
with open(path, "w") as f:
    json.dump(data, f, indent=2)
print(f"Registered Paseo provider in {path}")
PY
    if [ "$PASEO_FAILED" -eq 0 ]; then
      if ! paseo reload >/tmp/harsnake-paseo-reload.log 2>&1; then
        log "Paseo reload failed; see /tmp/harsnake-paseo-reload.log"
        PASEO_FAILED=1
      else
        PASEO_CONFIGURED=true
        log "Paseo provider registered and reloaded"
      fi
    fi
  fi
else
  log "Paseo provider not registered. To register it later:"
  log "  sh install.sh --paseo"
fi

mkdir -p "$DATA_DIR"
cat > "$DATA_DIR/install.json" <<EOF
{
  "version": "$VERSION",
  "channel": "stable",
  "installed_at": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "install_dir": "$INSTALL_DIR",
  "config_path": "$CONFIG_DIR/config.toml",
  "paseo_provider": $PASEO_CONFIGURED,
  "source": "github:$REPO"
}
EOF

"$INSTALL_DIR/harsnake" --version
case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *) log "Add Harsnake to PATH: export PATH=\"$INSTALL_DIR:\$PATH\"" ;;
esac
log "Installed Harsnake $VERSION"
if [ "$PASEO_FAILED" -eq 1 ]; then
  exit 4
fi
