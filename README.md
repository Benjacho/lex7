# lex7

**Context7 for Peruvian Law + the Legal Peru AI Index.**

`lex7` connects frontier LLMs (Claude, ChatGPT, Gemini, Cursor) directly to verified Peruvian statutes (MINJUSDH SPIJ) and live 2026–2031 Congress bills (SPLey), paired with a deterministic legal hallucination benchmark measuring **Precision × Cost × Latency**.

Built on top of the Lean-verified open datasets of [`crafter-research/leyes-pe`](https://github.com/crafter-research/leyes-pe) (MIT License, Crafter Research).

## Stack & Layout

Pure-Rust monorepo powered by **Rust** + **Laravel for Rust (`laravel-rust`)**:

- `crates/lex7-core` — SQLite FTS5 store, norm resolver, 4-state citation verifier, Congress query engine, shared MCP JSON-RPC dispatcher, and deterministic benchmark grader
- `crates/lex7-mcp` — Standalone CLI & local `stdio` MCP server (`resolve_norm`, `get_article`, `search_articles`, `verify_citations`, `query_congreso`)
- `crates/lex7-bench` — Deterministic benchmark grader for [`data/bench/pilot-v0.1.jsonl`](data/bench/pilot-v0.1.jsonl)
- `apps/web` — `laravel-rust` full-stack app serving hosted `POST /api/mcp`, REST `/api/v1/*`, and the **Legal Peru AI Index** frontend

## Quick Start

```bash
# 1. Download verbatim SPIJ articles (12 MB, SHA-256 verified) and build data/lex7.sqlite
bash scripts/setup-data.sh

# 2. Run the full Rust test suite (lex7-core + apps/web MCP & API tests)
cargo test --workspace

# 3. Verify citations or run the local stdio MCP server
cargo run -p lex7-mcp -- ref --db data/lex7.sqlite DS-055-99-EF 34-A
cargo run -p lex7-mcp -- serve --db data/lex7.sqlite

# 4. Inspect pilot benchmark cases
cargo run -p lex7-bench -- list --bench data/bench/pilot-v0.1.jsonl
```

## License

Code licensed under [MIT](LICENSE). Official Peruvian statutory texts (MINJUSDH SPIJ / Congreso SPLey) are public domain under Decreto Legislativo N.° 822, Art. 9. Grounded on [`crafter-research/leyes-pe`](https://github.com/crafter-research/leyes-pe).
