#!/usr/bin/env bash
# Assemble a leyes-pe snapshot and ingest it into a SQLite index.
# Usage: scripts/build-index.sh <leyes-pe-ref> <out-dir>
#
# <leyes-pe-ref> is a release tag of LEYES_PE_REPO (default crafter-research/leyes-pe), or any
# commit of it. The articles come from that tag's release; a commit has no release, so set
# ARTICLES_URL and ARTICLES_SHA256 to say where they are. Writes <out-dir>/lex7.sqlite and
# <out-dir>/meta.json.
#
# The index also holds the norm catalog pinned in data/catalog/catalog.lock: every norm SPIJ
# lists, so it can tell a norm it has no text for from one that does not exist. Set CATALOG_DIR
# to a directory scripts/spij-catalog.py wrote to build with that catalog instead.
#
# It also holds the texts pinned in data/texts/texts.lock: norms leyes-pe lacks, read from SPIJ
# by scripts/spij-texts.py. Set TEXTS_DIR to a directory that script wrote to build with those
# instead. With texts, <out-dir>/base.sqlite is the index of leyes-pe alone, which is what the
# preregistered benchmark is drawn from.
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

CATALOG_LOCK="$ROOT_DIR/data/catalog/catalog.lock"
if [ -z "${CATALOG_DIR:-}" ] && [ -f "$CATALOG_LOCK" ]; then
  # shellcheck source=../data/catalog/catalog.lock
  . "$CATALOG_LOCK"
  CATALOG_DIR="$OUT/catalog"
  mkdir -p "$CATALOG_DIR"
  echo "Downloading the norm catalog $CATALOG_TAG..."
  curl -fsSL --retry 3 -o "$CATALOG_DIR/spij-catalog.jsonl" "$CATALOG_URL"
  cp "$ROOT_DIR/data/catalog/spij-catalog.manifest.json" "$CATALOG_DIR/"
fi

CATALOG_ARGS=()
if [ -n "${CATALOG_DIR:-}" ]; then
  expected="$(grep -o '"sha256": *"[0-9a-f]*"' "$CATALOG_DIR/spij-catalog.manifest.json" | grep -o '[0-9a-f]\{64\}' || true)"
  actual="$(sha256_of "$CATALOG_DIR/spij-catalog.jsonl")"
  if [ -z "$expected" ] || [ "$actual" != "$expected" ]; then
    echo "Checksum mismatch for the norm catalog: its manifest says '${expected}', got $actual" >&2
    exit 1
  fi
  CATALOG_ARGS=(--catalog "$CATALOG_DIR")
fi

TEXTS_LOCK="$ROOT_DIR/data/texts/texts.lock"
if [ -z "${TEXTS_DIR:-}" ] && [ -f "$TEXTS_LOCK" ]; then
  # shellcheck source=../data/texts/texts.lock
  . "$TEXTS_LOCK"
  TEXTS_DIR="$OUT/texts"
  mkdir -p "$TEXTS_DIR"
  echo "Downloading the texts $TEXTS_TAG..."
  curl -fsSL --retry 3 -o "$TEXTS_DIR/spij-texts.jsonl" "$TEXTS_URL"
  cp "$ROOT_DIR/data/texts/spij-texts.manifest.json" "$TEXTS_DIR/"
fi

TEXTS_ARGS=()
rm -f "$OUT/base.sqlite"
if [ -n "${TEXTS_DIR:-}" ]; then
  expected="$(grep -o '"articles_sha256": *"[0-9a-f]*"' "$TEXTS_DIR/spij-texts.manifest.json" | grep -o '[0-9a-f]\{64\}' || true)"
  actual="$(sha256_of "$TEXTS_DIR/spij-texts.jsonl")"
  if [ -z "$expected" ] || [ "$actual" != "$expected" ]; then
    echo "Checksum mismatch for the texts: their manifest says '${expected}', got $actual" >&2
    exit 1
  fi
  TEXTS_ARGS=(--texts "$TEXTS_DIR")
  $LEX7_MCP ingest --snapshot "$SNAP" --articles "$ARTICLES" --out "$OUT/base.sqlite" > /dev/null
fi

$LEX7_MCP ingest --snapshot "$SNAP" --articles "$ARTICLES" ${CATALOG_ARGS[@]+"${CATALOG_ARGS[@]}"} \
  ${TEXTS_ARGS[@]+"${TEXTS_ARGS[@]}"} --out "$OUT/lex7.sqlite" | tee "$OUT/meta.json"
