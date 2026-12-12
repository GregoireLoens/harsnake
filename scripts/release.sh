#!/usr/bin/env bash
set -euo pipefail

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
[ -n "$VERSION" ] || { echo "cannot read version from Cargo.toml" >&2; exit 1; }
TARGET="${1:-$(rustc -vV | sed -n 's/^host: //p')}"
OUT="dist/release"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$OUT"

cargo build --release
BIN="target/release/harsnake"
"$BIN" --version | grep -q "$VERSION" || {
  echo "binary version does not match Cargo.toml ($VERSION)" >&2
  exit 1
}

BINARY_TAR="harsnake-v$VERSION-$TARGET.tar.gz"
mkdir -p "$STAGE/binary"
cp "$BIN" "$STAGE/binary/harsnake"
cp harsnake.toml.example README.md LICENSE "$STAGE/binary/"
cp -R logo "$STAGE/binary/logo"
tar -czf "$OUT/$BINARY_TAR" -C "$STAGE/binary" .

(
  cd "$OUT"
  rm -f SHA256SUMS
  sha256sum "$BINARY_TAR" > SHA256SUMS
)
ls -lh "$OUT"
cat "$OUT/SHA256SUMS"
