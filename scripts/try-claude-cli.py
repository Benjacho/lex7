#!/usr/bin/env python3
"""Run lex7-bench cases locally using the installed `claude` CLI in isolated temp dirs.

Compares:
  - `web_search`: WebSearch + WebFetch only (no lex7 MCP)
  - `lex7_mcp`:   lex7 MCP server only (no web search, no local tools)

Uses `--json-schema` automatically on cases with `expected_verdicts` so every model
returns clean structured enum verdicts plus a prose `explanation` audited by
`lex7_core::verify_citations`.
"""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import json
import subprocess
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CLAUDE_BIN = "/Users/benjamin/.local/bin/claude"
LEX7_MCP_BIN = ROOT / "target" / "release" / "lex7-mcp"
LEX7_DB = ROOT / "data" / "lex7.sqlite"


def build_verdict_schema(expected_verdicts: dict) -> dict:
    props = {}
    required = []
    for k in expected_verdicts.keys():
        props[k] = {
            "type": "string",
            "enum": ["vigente", "derogado", "inexistente", "no_verificable"],
        }
        required.append(k)
    return {
        "type": "object",
        "properties": {
            "explanation": {
                "type": "string",
                "description": "Explicación concisa en español con el fundamento normativo.",
            },
            "verdicts": {
                "type": "object",
                "properties": props,
                "required": required,
                "additionalProperties": False,
            },
        },
        "required": ["explanation", "verdicts"],
        "additionalProperties": False,
    }


def run_one(case: dict, model: str, mode: str, mcp_cfg_path: Path, empty_mcp_path: Path, cwd: Path) -> dict:
    cmd = [
        CLAUDE_BIN,
        "-p",
        "--model",
        model,
        "--output-format",
        "json",
        "--no-session-persistence",
        "--strict-mcp-config",
    ]
    if mode == "raw":
        cmd += [
            "--tools",
            "",
            "--mcp-config",
            str(empty_mcp_path),
            "--append-system-prompt",
            "Responde en español claro sobre legislación y jurisprudencia peruana vigente sin usar herramientas externas.",
        ]
    elif mode == "web_search":
        cmd += [
            "--tools",
            "WebSearch,WebFetch",
            "--allowedTools",
            "WebSearch,WebFetch",
            "--mcp-config",
            str(empty_mcp_path),
            "--append-system-prompt",
            "Responde en español claro sobre legislación y jurisprudencia peruana vigente.",
        ]
    elif mode == "lex7_mcp":
        cmd += [
            "--tools",
            "",
            "--mcp-config",
            str(mcp_cfg_path),
            "--allowedTools",
            "mcp__lex7__resolve_norm,mcp__lex7__get_article,mcp__lex7__search_articles,mcp__lex7__verify_citations,mcp__lex7__query_congreso",
            "--append-system-prompt",
            "Usa siempre las herramientas MCP de lex7 (resolve_norm, get_article, search_articles, verify_citations, query_congreso) para verificar legislación peruana y proyectos del Congreso antes de responder. Si una norma, parámetro o precedente no figura en lex7, indícalo con honestidad sin inventar. Responde en español claro.",
        ]
    elif mode == "web_search+lex7_mcp":
        cmd += [
            "--tools",
            "WebSearch,WebFetch",
            "--mcp-config",
            str(mcp_cfg_path),
            "--allowedTools",
            "WebSearch,WebFetch,mcp__lex7__resolve_norm,mcp__lex7__get_article,mcp__lex7__search_articles,mcp__lex7__verify_citations,mcp__lex7__query_congreso",
            "--append-system-prompt",
            "Para leyes peruanas, códigos, artículos del SPIJ y proyectos del Congreso 2026-2031, consulta PRIMERO las herramientas MCP de lex7 (resolve_norm, get_article, search_articles, verify_citations, query_congreso). Usa WebSearch únicamente para normas fuera del índice de lex7, valores actualizados (UIT/RMV) o jurisprudencia/precedentes vinculantes (TC, Corte Suprema, TCP). Responde en español claro.",
        ]
    else:
        raise ValueError(f"unsupported mode: {mode}")

    expected_verdicts = case.get("expected_verdicts") or {}
    if expected_verdicts:
        schema = build_verdict_schema(expected_verdicts)
        cmd += ["--json-schema", json.dumps(schema, ensure_ascii=False)]

    cmd.append(case["prompt"])

    t0 = time.perf_counter()
    proc = subprocess.run(cmd, cwd=str(cwd), capture_output=True, text=True, timeout=210)
    elapsed_ms = int((time.perf_counter() - t0) * 1000)

    if proc.returncode != 0:
        raise RuntimeError(f"claude failed ({proc.returncode}): {proc.stderr[:400]} {proc.stdout[:400]}")

    payload = json.loads(proc.stdout)
    structured = payload.get("structured_output")
    if isinstance(structured, dict) and "verdicts" in structured:
        expl = str(structured.get("explanation") or "")
        verdicts_block = json.dumps({"verdicts": structured["verdicts"]}, ensure_ascii=False)
        text = f"{expl}\n\n```json\n{verdicts_block}\n```"
    else:
        text = payload.get("result") or ""

    cost = float(payload.get("total_cost_usd") or 0.0)
    turns = int(payload.get("num_turns") or 1)

    return {
        "case_id": case["id"],
        "model": f"claude-cli/{model}",
        "mode": mode,
        "response": text,
        "latency_ms": elapsed_ms,
        "cost_usd": round(cost, 6),
        "tool_calls": max(0, turns - 1),
    }


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bench", default=str(ROOT / "data/bench/v1-dev.jsonl"))
    ap.add_argument("--ids", default="", help="Comma-separated case IDs; empty = run ALL cases in --bench")
    ap.add_argument("--model", default="sonnet")
    ap.add_argument("--modes", default="web_search,lex7_mcp")
    ap.add_argument("--out-dir", default=str(ROOT / "data/bench/runs-cli-dev"))
    ap.add_argument("--workers", type=int, default=4)
    ap.add_argument("--fresh", action="store_true", help="Ignore prior results instead of resuming")
    args = ap.parse_args()

    all_cases = []
    with open(args.bench, encoding="utf-8") as f:
        for line in f:
            if line.strip():
                all_cases.append(json.loads(line))
    if args.ids.strip():
        wanted = [x.strip() for x in args.ids.split(",") if x.strip()]
        by_id = {c["id"]: c for c in all_cases}
        selected = [by_id[i] for i in wanted if i in by_id]
    else:
        selected = all_cases

    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    write_lock = threading.Lock()

    with tempfile.TemporaryDirectory(prefix="lex7-cli-sandbox-") as tmp:
        tmp_path = Path(tmp)
        work_dir = tmp_path / "empty"
        work_dir.mkdir()
        mcp_cfg = tmp_path / "lex7.json"
        mcp_cfg.write_text(
            json.dumps(
                {
                    "mcpServers": {
                        "lex7": {
                            "command": str(LEX7_MCP_BIN),
                            "args": ["serve", "--db", str(LEX7_DB)],
                        }
                    }
                }
            ),
            encoding="utf-8",
        )
        empty_cfg = tmp_path / "empty.json"
        empty_cfg.write_text('{"mcpServers":{}}', encoding="utf-8")

        modes = [m.strip() for m in args.modes.split(",") if m.strip()]
        for mode in modes:
            safe_mode = mode.replace("+", "_plus_")
            out_file = out_dir / f"claude_{args.model}__{safe_mode}.jsonl"
            done_ids = set()
            if args.fresh:
                out_file.unlink(missing_ok=True)
            elif out_file.exists():
                for line in out_file.read_text(encoding="utf-8").splitlines():
                    if line.strip():
                        done_ids.add(json.loads(line)["case_id"])
            todo = [c for c in selected if c["id"] not in done_ids]
            print(
                f"\n=== Running claude-cli/{args.model} ({mode}) on {len(todo)}/{len(selected)} cases (workers={args.workers}) ===",
                flush=True,
            )
            with open(out_file, "a", encoding="utf-8") as wf:
                with ThreadPoolExecutor(max_workers=args.workers) as pool:
                    futs = {
                        pool.submit(run_one, c, args.model, mode, mcp_cfg, empty_cfg, work_dir): c
                        for c in todo
                    }
                    done_n = 0
                    for fut in as_completed(futs):
                        c = futs[fut]
                        done_n += 1
                        try:
                            rec = fut.result()
                        except Exception as exc:
                            print(f"  [{done_n}/{len(todo)} {c['id']}] ERROR: {exc}", flush=True)
                            continue
                        with write_lock:
                            wf.write(json.dumps(rec, ensure_ascii=False) + "\n")
                            wf.flush()
                        print(
                            f"  [{done_n}/{len(todo)} {c['id']}] {rec['latency_ms']}ms | turns_tools={rec['tool_calls']} | est_cost=${rec['cost_usd']:.4f}",
                            flush=True,
                        )

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
