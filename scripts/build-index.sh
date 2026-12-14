#!/usr/bin/env bash
# Assemble a leyes-pe snapshot and ingest it into a SQLite index.
# Usage: scripts/build-index.sh <leyes-pe-ref> <out-dir>
#
# <leyes-pe-ref> is a release tag of LEYES_PE_REPO (default crafter-research/leyes-pe), or any
# commit of it. The articles come from that tag's release; a commit has no release, so set
# ARTICLES_URL and ARTICLES_SHA256 to say where they are. Writes <out-dir>/lex7.sqlite and
# <out-dir>/meta.json.
set -euo pipefail

REF="${1:?usage: build-index.sh <leyes-pe-ref> <out-dir>}"
OUT="${2:?usage: build-index.sh <leyes-pe-ref> <out-dir>}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REPO="${LEYES_PE_REPO:-crafter-research/leyes-pe}"
LEX7_MCP="${LEX7_MCP:-cargo run --quiet --release --manifest-path $ROOT_DIR/Cargo.toml -p lex7-mcp --}"

RELEASE="https://github.com/$REPO/releases/download/$REF"
RAW="https://raw.githubusercontent.com/$REPO/$REF"
SNAP="$OUT/snapshot"
ARTICLES="$SNAP/leyes-pe-articulos.jsonl"

sha256_of() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

mkdir -p "$SNAP"
rm -f "$OUT/lex7.sqlite"

if [ -n "${ARTICLES_URL:-}" ]; then
  expected="${ARTICLES_SHA256:?ARTICLES_SHA256 is required with ARTICLES_URL}"
  echo "Downloading articles from $ARTICLES_URL..."
  curl -fsSL --retry 3 -o "$ARTICLES" "$ARTICLES_URL"
else
  echo "Downloading articles from the $REPO $REF release..."
  curl -fsSL --retry 3 -o "$SNAP/SHA256SUMS.txt" "$RELEASE/SHA256SUMS.txt"
  curl -fsSL --retry 3 -o "$ARTICLES" "$RELEASE/leyes-pe-articulos.jsonl"
  expected="$(grep ' leyes-pe-articulos.jsonl$' "$SNAP/SHA256SUMS.txt" | cut -d' ' -f1)"
fi

actual="$(sha256_of "$ARTICLES")"
if [ -z "$expected" ] || [ "$actual" != "$expected" ]; then
  echo "Checksum mismatch for the articles: expected '${expected}', got $actual" >&2
  exit 1
fi

for file in \
  web/lint-index.json web/congreso.json \
  data/manifest.json data/hierarchy.json data/findings.json \
  data/finding_theorems.json data/theorem_locs.json data/deep_read.json; do
  curl -fsSL --retry 3 -o "$SNAP/$(basename "$file")" "$RAW/$file"
done

$LEX7_MCP ingest --snapshot "$SNAP" --articles "$ARTICLES" --out "$OUT/lex7.sqlite" | tee "$OUT/meta.json"
