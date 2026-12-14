#!/usr/bin/env bash
# Download the index pinned in data/index.lock and verify its checksum.
# Usage: scripts/fetch-index.sh [out.sqlite]   (default: data/lex7.sqlite)
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=../data/index.lock
. "$ROOT_DIR/data/index.lock"

OUT="${1:-$ROOT_DIR/data/lex7.sqlite}"
TMP="$OUT.download"

sha256_of() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

mkdir -p "$(dirname "$OUT")"
echo "Downloading $INDEX_TAG..."
curl -fsSL --retry 3 -o "$TMP" "$INDEX_URL"

actual="$(sha256_of "$TMP")"
if [ "$actual" != "$INDEX_SHA256" ]; then
  rm -f "$TMP"
  echo "Checksum mismatch for $INDEX_URL: expected $INDEX_SHA256, got $actual" >&2
  exit 1
fi

mv "$TMP" "$OUT"
echo "$OUT is $INDEX_TAG ($ARTICLES_COUNT articles, leyes-pe $LEYES_PE_REF)."
