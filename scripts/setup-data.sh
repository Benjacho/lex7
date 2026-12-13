#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SNAP_DIR="$ROOT_DIR/data/snapshots/leyes-pe-v0.3.0"
RELEASE_BASE="https://github.com/crafter-research/leyes-pe/releases/download/v0.3.0"

mkdir -p "$SNAP_DIR"

echo "Downloading leyes-pe v0.3.0 verbatim SPIJ articles..."
curl -fsSL -o "$SNAP_DIR/SHA256SUMS.txt" "$RELEASE_BASE/SHA256SUMS.txt"
curl -fsSL -o "$SNAP_DIR/leyes-pe-articulos.jsonl" "$RELEASE_BASE/leyes-pe-articulos.jsonl"

echo "Verifying SHA-256 checksum..."
(cd "$SNAP_DIR" && grep "leyes-pe-articulos.jsonl" SHA256SUMS.txt | shasum -a 256 -c -)

echo "Building SQLite FTS5 database at data/lex7.sqlite..."
cargo run --manifest-path "$ROOT_DIR/Cargo.toml" -p lex7-mcp -- ingest \
  --snapshot "$SNAP_DIR" \
  --articles "$SNAP_DIR/leyes-pe-articulos.jsonl" \
  --out "$ROOT_DIR/data/lex7.sqlite"

echo "Done! data/lex7.sqlite is ready."
