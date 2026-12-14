#!/usr/bin/env bash
# Refuse an index that would regress production.
# Usage: scripts/index-gate.sh <index.sqlite> <meta.json>
#
# Checks that the article count did not drop below the pinned index, that every article in
# data/index-required.txt resolves as in force, that the norm catalog (when the index has one)
# holds what SPIJ declared, that the index holds the texts pinned in data/texts/texts.lock, and
# that the preregistered benchmark still regenerates byte-identical. The benchmark is drawn from
# leyes-pe alone: when base.sqlite sits beside the index (scripts/build-index.sh writes it for an
# index with texts), it is regenerated from that. ALLOW_BENCHMARK_DRIFT=1 turns the last check
# into a warning.
set -euo pipefail

DB="${1:?usage: index-gate.sh <index.sqlite> <meta.json>}"
META="${2:?usage: index-gate.sh <index.sqlite> <meta.json>}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LEX7_MCP="${LEX7_MCP:-cargo run --quiet --release --manifest-path $ROOT_DIR/Cargo.toml -p lex7-mcp --}"
LEX7_BENCH="${LEX7_BENCH:-cargo run --quiet --release --manifest-path $ROOT_DIR/Cargo.toml -p lex7-bench --}"
# shellcheck source=../data/index.lock
. "$ROOT_DIR/data/index.lock"

sha256_of() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

failures=0
fail() { echo "FAIL  $*"; failures=$((failures + 1)); }
pass() { echo "ok    $*"; }

count="$(grep -o '"articles_count": *[0-9]*' "$META" | grep -o '[0-9]*$')"
if [ "$count" -ge "$ARTICLES_COUNT" ]; then
  pass "article count $count (pinned index has $ARTICLES_COUNT)"
else
  fail "article count dropped to $count (pinned index has $ARTICLES_COUNT)"
fi

while read -r law article; do
  case "$law" in '' | '#'*) continue ;; esac
  if $LEX7_MCP ref --db "$DB" "$law" "$article" 2>/dev/null | grep -q '"reason": "in_index"'; then
    pass "$law $article is in the index"
  else
    fail "$law $article is missing from the index"
  fi
done < "$ROOT_DIR/data/index-required.txt"

if problem="$($LEX7_MCP coverage --db "$DB" --check 2>&1 > /dev/null)"; then
  pass "norm catalog holds what SPIJ declared and counts every indexed norm"
elif echo "$problem" | grep -q "without a norm catalog" && [ ! -f "$ROOT_DIR/data/catalog/catalog.lock" ]; then
  echo "skip  this index has no norm catalog"
else
  fail "$problem"
fi

TEXTS_MANIFEST="$ROOT_DIR/data/texts/spij-texts.manifest.json"
if [ -f "$ROOT_DIR/data/texts/texts.lock" ]; then
  texts_sha="$(grep -o '"articles_sha256": *"[0-9a-f]*"' "$TEXTS_MANIFEST" | grep -o '[0-9a-f]\{64\}' || true)"
  if [ -n "$texts_sha" ] && $LEX7_MCP coverage --db "$DB" 2>/dev/null | grep -q "\"sha256\": \"$texts_sha\""; then
    pass "index holds the pinned texts"
  else
    fail "index does not hold the texts pinned in data/texts/texts.lock"
  fi
fi

BENCH_DB="$DB"
if [ -f "$(dirname "$DB")/base.sqlite" ]; then
  BENCH_DB="$(dirname "$DB")/base.sqlite"
fi
BENCH_OUT="$(mktemp -d)"
trap 'rm -rf "$BENCH_OUT"' EXIT
$LEX7_BENCH generate --db "$BENCH_DB" --out-dir "$BENCH_OUT" > /dev/null
while read -r expected path; do
  [ -n "$expected" ] || continue
  name="$(basename "$path")"
  actual="$(sha256_of "$BENCH_OUT/$name")"
  if [ "$actual" = "$expected" ]; then
    pass "benchmark $name regenerates byte-identical"
  elif [ "${ALLOW_BENCHMARK_DRIFT:-0}" = "1" ]; then
    echo "warn  benchmark $name changed (allowed by ALLOW_BENCHMARK_DRIFT)"
  else
    fail "benchmark $name no longer matches data/bench/SHA256SUMS.txt"
  fi
done < "$ROOT_DIR/data/bench/SHA256SUMS.txt"

if [ "$failures" -gt 0 ]; then
  echo "Index rejected: $failures check(s) failed."
  exit 1
fi
echo "Index accepted."
