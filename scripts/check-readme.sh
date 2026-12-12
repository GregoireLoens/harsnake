#!/usr/bin/env bash
set -euo pipefail

README="README.md"
[ -f "$README" ] || { echo "README.md missing" >&2; exit 1; }

required=(
  "Harsnake"
  "## Install"
  "## Quick start"
  "## Paseo"
  "## Update"
  "## Configuration"
  "## CLI"
  "## ACP"
  "## Skills"
  "## MCP"
  "## Security"
  "## Troubleshooting"
  "## Development"
  "## License"
)
for heading in "${required[@]}"; do
  grep -qF "$heading" "$README" || { echo "README missing: $heading" >&2; exit 1; }
done

[ -f "logo/tete-serpent.png" ] || { echo "logo/tete-serpent.png missing" >&2; exit 1; }

# Check local Markdown links (ignore http, mailto, anchors).
grep -oE '\]\([^)]+\)' "$README" | sed 's/^](//; s/)$//' | while read -r link; do
  case "$link" in
    http:*|https:*|mailto:*|\#*) continue ;;
  esac
  target="${link%%#*}"
  [ -e "$target" ] || { echo "README broken link: $link" >&2; exit 1; }
done

echo "README checks OK"
