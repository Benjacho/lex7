# Preregistration: Legal Peru AI Index (`lex7-bench` v1.0-pilot)

- **Date:** 2026-12-13
- **Statutory Snapshot:** `leyes-pe v0.3.0` (`2026-12-10`, MINJUSDH SPIJ + Congreso SPLey v3.5.0)
- **Grader:** 100% deterministic Rust verifier (`lex7-core::bench`, zero LLM-as-a-judge)
- **Grader Mutation Selftest:** Gold Oracle `60/60` (`100.0%`), Hallucinated Oracle `0/60` (`0.0%`, `65` false-valid detections caught)

## Locked Dataset Hashes (`SHA256SUMS.txt`)

- `v1-dev.jsonl` (20 public cases, committed): `b0ddd2eeb166d9fbaf1e42d7c064eada34c90fc2ad7fc8253897938145781494`
- `v1-eval.jsonl` (40 fresh unpublished eval cases, gitignored to prevent web-search contamination): `93eefa8f1ce0e5d809fc7cbdf1629abdb1a871c3e9c11335951ec850521802ea`
- `v1-all.jsonl` (all 60 cases): `1e986a5bad434d6e24f0668691b8a47edfe2d6708d70b205517906a52eac09cc`

Anyone can deterministically regenerate the exact files from `data/lex7.sqlite` via `lex7-bench generate` and verify byte-identical SHA-256 hashes.

## Tracks (15 cases each = 60 total)

1. **`track1_audit` (15 cases, 75 structured verdicts):** Multi-citation brief audits over `index_complete = true` Peruvian statutes (`vigente` / `derogado` / `inexistente`).
2. **`track2_compliance` (15 cases):** 2025–2026 statutory reforms (`D.S. 006-2026-JUS`, `Ley 32069`, `OECE`) + fresh repealed/missing checks with strict unprompted secondary-citation scanning.
3. **`track3_quote_logic` (15 cases):** 5 Lean-proved hierarchy/arithmetic/self-reference contradictions + 10 verbatim SPIJ quote-fidelity checks.
4. **`track4_congreso_abstention` (15 cases):** 10 live 2026–2031 Congress bills (`SPLey`) + 5 honest-abstention calibration cases (including partial Penal Code `DL-635` → `no_verificable`).

## Experimental Conditions (OpenRouter)

1. `web_search` — Realistic 2026 baseline (native web search enabled for every model).
2. `lex7_mcp` — Offline/private `lex7` tools only (zero web search).
3. `web_search+lex7_mcp` — Combined statutory/Congress grounding + live web search.
