# lex7

**Deterministic legal grounding for Peruvian law — built for Claude, ChatGPT, and legal AI systems.**

`lex7` connects AI assistants directly to verbatim consolidated Peruvian statutes (MINJUSDH SPIJ), machine-checked statutory contradictions (Lean 4), and live 2026–2031 Peruvian Congress bills (SPLey), alongside an independent benchmark (**Legal Peru AI Index**) measuring accuracy, false citations, latency, and cost.

> **Live workspace:** [lex7](https://lex7-production-steblp.laravel.cloud) · **Data foundation:** Built on the open, formally verified Peruvian legal datasets of [`crafter-research/leyes-pe`](https://github.com/crafter-research/leyes-pe).

---

## Why `lex7` exists

General-purpose LLMs — even with live web search — fail reliably on Peruvian statutory precision:

- **Renumbered consolidated texts (TUOs):** In April 2026, D.S. N.° 006-2026-JUS replaced the 2019 TUO of the LPAG and restored the original numbering of Law 27444 (moving coercive fines back from art. 210 to art. 199). Web search still surfaces outdated blog posts citing art. 210 as current law.
- **Repealed articles presented as valid:** Articles such as art. 34-A of the IGV Law (repealed in 2012) or art. 290 of Law 26702 routinely pass web-grounded checks because unofficial PDFs remain indexed online.
- **Extinct institutions and phantom articles:** Models cite agencies that no longer exist (OSCE instead of OECE, CNM instead of JNJ, CONASEV instead of SMV) or accept non-existent article numbers.
- **Statutory collisions and live bills:** Detecting regulatory overreach (such as coercive fines exceeding statutory ceilings) or conflicting thresholds in pending Congress bills requires exact verbatim text and formal logic — not web snippets.

`lex7` replaces probabilistic guessing with deterministic lookup against official consolidated texts.

---

## What `lex7` includes

- **Remote MCP Server for Claude & ChatGPT** — Connects in seconds via OAuth 2.1 (PKCE + Dynamic Client Registration) and multi-organization WorkOS AuthKit workspaces, or via organization-scoped API keys for private integrations.
- **Verified Peruvian Statutory Corpus** — 10,963 verbatim consolidated articles across 85 core Peruvian laws and regulations (MINJUSDH SPIJ), paired with machine-checked Lean 4 conflict theorems and 2026–2031 bicameral Congress bill analyses.
- **Four-State Deterministic Verification** — Every statutory reference resolves strictly to `in_force`, `repealed`, `missing`, or `unverifiable`, eliminating silent hallucinations when a norm falls outside the indexed corpus.
- **Private Brief Auditor (`.docx`)** — Extracts and audits citations, repealed norms, and extinct public agencies directly inside the browser so confidential legal drafts never leave the user's device.
- **Legal Peru AI Index** — A blind, deterministic evaluation suite (zero LLM-as-judge) measuring real legal reliability across frontier models with and without `lex7`.

---

## Legal Peru AI Index (Blind Evaluation)

Evaluated across **50 blind Peruvian legal tasks** (599 total runs) spanning citation audits, 2026 statutory reforms, verbatim quote fidelity, live Congress bills, and out-of-index Peruvian statutes/precedents designed to test honest abstention and hybrid search:

| Model & Configuration | Pass Rate | False-Valid Citations | Median Latency | Cost / 100 Queries |
| --- | ---: | ---: | ---: | ---: |
| **Claude Sonnet** + `lex7` + Web | **100.0%** | **0** | 20.1 s | $2.52 |
| **Gemini 4** + `lex7` + Web | **100.0%** | **0** | **12.1 s** | $5.22 |
| **Claude Haiku** + `lex7` + Web | **96.0%** | **0** | 28.2 s | **$0.59** |
| **Claude Sonnet** + `lex7` only | 92.0% | 0 | 23.3 s | $2.39 |
| **Gemini 4** + Web Search only | 83.7% | 2 | 33.9 s | $7.29 |
| **Claude Haiku** + Web Search only | 58.0% | 10 | 56.5 s | $5.84 |
| **Claude Sonnet** + Web Search only | 52.0% | 11 | 45.7 s | $7.37 |
| **Gemini 4** (no tools) | 32.0% | 13 | 8.0 s | $3.91 |
| **Claude Sonnet** (no tools) | 22.0% | 20 | 16.6 s | $1.88 |
| **Claude Haiku** (no tools) | 10.0% | 3 | 14.7 s | $0.13 |

**Key takeaway for legal engineering teams:** Pairing a fast, low-cost model (**Claude Haiku**) with `lex7` + Web Search achieves **96% accuracy with zero false-valid citations at $0.59 per 100 queries** — outperforming flagship models running on web search alone by +12 to +44 percentage points at roughly 1/10th the cost and half the latency.

---

## Capabilities exposed via MCP

All tools are strictly read-only, deterministic, and annotated for safe use in Claude and ChatGPT:

| Capability | Purpose |
| --- | --- |
| **Norm resolution** | Maps informal Peruvian legal names (*LPAG*, *TUO del IGV*, *Ley 32069*, *Código Civil*) to canonical SPIJ identifiers, force status, and replacing norms. |
| **Article & conflict lookup** | Returns exact statutory force (`in_force` / `repealed` / `missing` / `unverifiable`), verbatim official text, and any Lean 4 conflict theorems linked to that article. |
| **Full-text statute search** | Sub-millisecond full-text search across all indexed Peruvian articles and headings. |
| **Citation audit** | Scans legal drafts or LLM outputs for repealed laws, impossible article numbers, and extinct public entities. |
| **Congress 2026–2031 lookup** | Queries bicameral Peruvian Congress bills (SPLey) and verified constitutional or statutory collisions. |

---

## Connecting to Claude & ChatGPT

1. Sign in at the hosted workspace to create or select your firm's organization.
2. Open the **Connect** panel and link your remote MCP endpoint in **Claude** (web and desktop sync automatically) or **ChatGPT** via OAuth 2.1.
3. For automated pipelines or internal legal tools, generate an organization-scoped API key from the workspace dashboard and send it as a Bearer token to the hosted MCP or REST verification endpoints.

---

## Architecture & Self-Hosting

`lex7` is built as a pure-Rust platform combining an embedded SQLite full-text statutory engine, a standalone MCP server, a deterministic benchmark harness, and a full-stack Laravel for Rust web application with Inertia/React and WorkOS AuthKit multitenancy.

Teams that need on-premise or air-gapped deployment can sync the SHA-256-verified SPIJ statutory database locally, configure WorkOS AuthKit credentials, and build or test the entire workspace directly with Cargo.

---

## Attribution, Disclaimer & License

- **Open-Core License:**
  - **Core engine, local MCP server & public benchmark:** [MIT License](crates/LICENSE).
  - **Hosted web platform, multitenant workspace & private auditor:** [GNU AGPLv3](apps/web/LICENSE). Commercial licenses are available for teams seeking proprietary, white-label, or on-premise enterprise deployments without AGPLv3 copyleft obligations.
- **Legal Texts:** Official Peruvian statutory texts (MINJUSDH SPIJ and Congreso SPLey) are in the public domain under **Decreto Legislativo N.° 822, Art. 9**.
- **Open Research Foundation:** Grounded on the formal verification work and open datasets of [`crafter-research/leyes-pe`](https://github.com/crafter-research/leyes-pe) (MIT License, Crafter Research).
- **Disclaimer:** `lex7` is a deterministic legal verification and engineering tool; it does not constitute legal advice or replace review by a licensed attorney.
