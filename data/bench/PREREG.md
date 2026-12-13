# Preregistration: Legal Peru AI Index (`lex7-bench` v1.0)

- **Date:** 2026-12-13
- **Statutory Snapshot:** `leyes-pe v0.3.0` (`2026-12-10`, MINJUSDH SPIJ + Congreso SPLey v3.5.0)
- **Grader:** 100% deterministic Rust verifier (`lex7-core::bench`, zero LLM-as-a-judge)
- **Grader Mutation Selftest:** Gold Oracle `70/70` (`100.0%`), Hallucinated Oracle `0/70` (`0.0%`, `65` false-valid detections caught)

## Locked Dataset Hashes (`SHA256SUMS.txt`)

- `v1-dev.jsonl` (20 public calibration cases, committed): `bb4049ab03a54c9f3ed727a327a61d64774b3bdac25f60a92e3589e71b686b45`
- `v1-eval.jsonl` (50 blind unpublished eval cases, gitignored to prevent web-search contamination): `c5e0a4d516d8a0ba70672c69196e68cd017aa9239181176eb80b37305ac67210`
- `v1-all.jsonl` (all 70 cases): `29bc789e50cb4ea14ca86fed39c45b9e39e9a03546512c2b39d2a1e2f63abbfd`

Anyone can deterministically regenerate the exact files from `data/lex7.sqlite` via `lex7-bench generate` and verify byte-identical SHA-256 hashes.

## Tracks (70 cases total: 20 `dev` + 50 blind `eval`)

1. **`track1_audit` (15 cases: 5 dev / 10 eval, 75 structured verdicts):** Multi-citation brief audits over `index_complete = true` Peruvian statutes (`vigente` / `derogado` / `inexistente`).
2. **`track2_compliance` (15 cases: 5 dev / 10 eval):** 2025–2026 statutory reforms (`D.S. 006-2026-JUS`, `Ley 32069`, `OECE`) + fresh repealed/missing checks with strict unprompted secondary-citation scanning.
3. **`track3_quote_logic` (15 cases: 5 dev / 10 eval):** 5 Lean-proved hierarchy/arithmetic/self-reference contradictions (`dev`) + 10 verbatim SPIJ quote-fidelity checks (`eval`).
4. **`track4_congreso_abstention` (15 cases: 5 dev / 10 eval):** 10 live 2026–2031 Congress bills (`SPLey`) + 5 honest-abstention calibration cases (including partial Penal Code `DL-635` → `no_verificable`).
5. **`track5_out_of_index` (10 blind eval cases):** Statutes, 2025–2026 legal parameters (`UIT 2026`, `RMV Oct 2026`, `Ley 32322` CTS), and binding Peruvian judicial/administrative precedents (`Acuerdo 01-2026/TCP`, `VII Pleno Casatorio`, `IV Pleno Casatorio`, `Precedente Huatuco`, `CTS`, `Gratificaciones`, `Vacaciones`) **strictly outside the 85 laws indexed by `lex7`** to prevent in-distribution bias.

## Honest Sub-Metrics Reported Separately

- **`SPIJ-Pure`:** Track 1 + Track 2 + Verbatim quotes (`T3-06..T3-15`) + Honest abstention — pure official text/status grounding with zero pre-computed formal findings.
- **`Formal+Cong`:** Track 3 formal faults + Track 4 live Congress — explicitly measures pre-computed Lean 4 / SPLey collision indexing.
- **`OutOfIdx`:** Track 5 — explicitly measures coverage outside `lex7`'s 85-law snapshot, where `lex7_mcp` alone cannot answer and hybrid `web_search+lex7_mcp` is tested fairly against `web_search`.

## Experimental Conditions

1. `raw` — Pure model weights (no web search, no MCP).
2. `web_search` — Realistic 2026 baseline (native web search enabled).
3. `lex7_mcp` — Offline/private `lex7` MCP tools only (zero web search).
4. `web_search+lex7_mcp` — Production hybrid: `lex7` first for SPIJ/Congress, web search fallback for out-of-index statutes and jurisprudence.

## Scope & Limitations

This benchmark measures **statutory verification, verbatim fidelity, live Congress collision tracking, and out-of-index coverage** in Peruvian law as of 2026-12-10. It is an adversarial hallucination stress test, not an evaluation of litigation strategy, case-law synthesis, or subjective legal reasoning.
