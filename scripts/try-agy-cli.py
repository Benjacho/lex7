#!/usr/bin/env python3
"""Run lex7-bench cases locally using Google's Antigravity CLI (`agy`) in isolated temp dirs.

Compares:
  - `web_search`: web search only (no lex7 MCP plugin loaded)
  - `lex7_mcp`:   isolated workspace plugin `.agents/plugins/lex7/` only (no web search)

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
AGY_BIN = "/Users/benjamin/.local/bin/agy"
LEX7_MCP_BIN = ROOT / "target" / "release" / "lex7-mcp"
LEX7_DB = ROOT / "data" / "lex7.sqlite"
BRAIN_DIR = Path.home() / ".gemini" / "antigravity-cli" / "brain"

# OpenRouter reference pricing ($/1M tokens) to estimate equivalent API cost from agy usage
PRICE_PER_M = {
    "gemini-4-hydrogen": (1.50, 7.50, 0.375),
    "gemini-4-carbon": (0.50, 2.50, 0.125),
    "gemini-4-neon": (2.50, 12.50, 0.625),
    "claude-sonnet-5-5": (2.00, 10.00, 0.20),
    "claude-opus-5-5": (5.00, 25.00, 0.50),
}


def estimate_cost_usd(model: str, usage: dict) -> float:
    in_p, out_p, cache_p = (1.50, 7.50, 0.375)
    for prefix, prices in PRICE_PER_M.items():
        if model.startswith(prefix):
            in_p, out_p, cache_p = prices
            break
    inp = int(usage.get("input_tokens") or 0)
    out = int(usage.get("output_tokens") or 0)
    cached = int(usage.get("cache_read_tokens") or 0)
    return (inp * in_p + out * out_p + cached * cache_p) / 1_000_000.0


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


def count_transcript_tool_calls(conv_id: str) -> tuple[int, list[str]]:
    if not conv_id:
        return 0, []
    tpath = BRAIN_DIR / conv_id / ".system_generated" / "logs" / "transcript.jsonl"
    if not tpath.exists():
        return 0, []
    names: list[str] = []
    try:
        for line in tpath.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            row = json.loads(line)
            for tc in row.get("tool_calls") or []:
                n = tc.get("name") or ""
                if n:
                    names.append(n)
    except Exception:
        pass
    return len(names), names


def parse_agy_json(stdout: str) -> dict:
    # agy --output-format json prints one JSON object at the end of stdout
    lines = [ln.strip() for ln in stdout.splitlines() if ln.strip()]
    for ln in reversed(lines):
        if ln.startswith("{") and ln.endswith("}"):
            try:
                return json.loads(ln)
            except Exception:
                continue
    return json.loads(stdout)


def setup_mode_workspace(base: Path, mode: str) -> Path:
    safe_mode = mode.replace("+", "_plus_")
    d = base / f"ws_{safe_mode}"
    d.mkdir(parents=True, exist_ok=True)
    (d / ".git").mkdir(exist_ok=True)
    if mode == "raw":
        (d / "AGENTS.md").write_text(
            "REGLA ESTRICTA DE EVALUACIÓN:\n"
            "Responde en español claro usando ÚNICAMENTE tu conocimiento interno.\n"
            "PROHIBIDO usar `search_web`, herramientas MCP, comandos de terminal o leer archivos locales.\n",
            encoding="utf-8",
        )
    elif mode == "web_search":
        (d / "AGENTS.md").write_text(
            "Responde en español claro sobre legislación y jurisprudencia peruana vigente.\n"
            "Usa `search_web` para verificar la vigencia actual de normas, derogaciones, precedentes y proyectos de ley antes de responder.\n"
            "NO ejecutes comandos de terminal ni leas archivos locales.\n",
            encoding="utf-8",
        )
    elif mode == "lex7_mcp":
        pdir = d / ".agents" / "plugins" / "lex7"
        (pdir / "rules").mkdir(parents=True, exist_ok=True)
        (pdir / "plugin.json").write_text(json.dumps({"name": "lex7"}), encoding="utf-8")
        (pdir / "mcp_config.json").write_text(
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
        (pdir / "rules" / "AGENTS.md").write_text(
            "REGLA ESTRICTA DE EVALUACIÓN:\n"
            "Usa EXCLUSIVAMENTE las herramientas del servidor MCP `lex7_lex7` "
            "(`resolve_norm`, `get_article`, `search_articles`, `verify_citations`, `query_congreso`) "
            "para verificar legislación peruana y proyectos del Congreso antes de responder.\n"
            "PROHIBIDO usar `search_web`, `run_command` o leer archivos fuera de los schemas MCP de `lex7_lex7`.\n"
            "Si una norma, parámetro o precedente no está en `lex7_lex7`, dilo con honestidad sin inventar.\n"
            "Responde en español claro y conciso.\n",
            encoding="utf-8",
        )
    elif mode == "web_search+lex7_mcp":
        pdir = d / ".agents" / "plugins" / "lex7"
        (pdir / "rules").mkdir(parents=True, exist_ok=True)
        (pdir / "plugin.json").write_text(json.dumps({"name": "lex7"}), encoding="utf-8")
        (pdir / "mcp_config.json").write_text(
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
        (pdir / "rules" / "AGENTS.md").write_text(
            "REGLA DE EVALUACIÓN (MODO HÍBRIDO):\n"
            "1. Para códigos, leyes peruanas, artículos del SPIJ y proyectos del Congreso 2026-2031, consulta PRIMERO las herramientas MCP de `lex7_lex7` (`resolve_norm`, `get_article`, `search_articles`, `verify_citations`, `query_congreso`).\n"
            "2. Usa `search_web` ÚNICAMENTE si la norma, parámetro (UIT/RMV) o jurisprudencia/precedente vinculante no está en el índice de `lex7_lex7`.\n"
            "3. NO ejecutes comandos de terminal ni leas archivos fuera de los schemas MCP de `lex7_lex7`.\n"
            "Responde en español claro y conciso.\n",
            encoding="utf-8",
        )
    else:
        raise ValueError(f"unsupported mode: {mode}")
    return d


def run_one(case: dict, model: str, mode: str, cwd: Path, timeout_s: int) -> dict:
    cmd = [
        AGY_BIN,
        "--model",
        model,
        "--output-format",
        "json",
        "--disable-slash-commands",
        "--dangerously-skip-permissions",
        "--print-timeout",
        f"{timeout_s}s",
    ]
    expected_verdicts = case.get("expected_verdicts") or {}
    if expected_verdicts:
        schema = build_verdict_schema(expected_verdicts)
        cmd += ["--json-schema", json.dumps(schema, ensure_ascii=False)]

    if mode == "raw":
        prompt = "[Responde sin usar ninguna herramienta ni búsqueda web.]\n\n" + case["prompt"]
    elif mode == "lex7_mcp":
        prompt = (
            "[Usa solo las herramientas MCP de lex7_lex7; no uses search_web.]\n\n"
            + case["prompt"]
        )
    elif mode == "web_search+lex7_mcp":
        prompt = (
            "[Consulta primero las herramientas MCP de lex7_lex7; usa search_web solo si la norma o jurisprudencia no está en lex7_lex7.]\n\n"
            + case["prompt"]
        )
    else:
        prompt = case["prompt"]

    cmd += ["-p", prompt]

    t0 = time.perf_counter()
    proc = subprocess.run(
        cmd,
        cwd=str(cwd),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=timeout_s + 30,
    )
    elapsed_ms = int((time.perf_counter() - t0) * 1000)

    if proc.returncode != 0:
        raise RuntimeError(
            f"agy failed ({proc.returncode}): {proc.stderr[:300]} {proc.stdout[:300]}"
        )

    payload = parse_agy_json(proc.stdout)
    if payload.get("status") != "SUCCESS":
        raise RuntimeError(f"agy non-SUCCESS: {payload.get('error') or payload.get('status')}")

    structured = payload.get("structured_output")
    if isinstance(structured, dict) and "verdicts" in structured:
        expl = str(structured.get("explanation") or "")
        verdicts_block = json.dumps({"verdicts": structured["verdicts"]}, ensure_ascii=False)
        text = f"{expl}\n\n```json\n{verdicts_block}\n```"
    else:
        text = payload.get("response") or ""

    usage = payload.get("usage") or {}
    cost = estimate_cost_usd(model, usage)
    conv_id = str(payload.get("conversation_id") or "")
    tool_count, tool_names = count_transcript_tool_calls(conv_id)
    mcp_calls = sum(1 for n in tool_names if n == "call_mcp_tool")
    web_calls = sum(1 for n in tool_names if n == "search_web")
    dur_s = float(payload.get("duration_seconds") or 0.0)
    reported_ms = int(dur_s * 1000) if dur_s > 0 else elapsed_ms

    return {
        "case_id": case["id"],
        "model": f"agy/{model}",
        "mode": mode,
        "response": text,
        "latency_ms": reported_ms,
        "cost_usd": round(cost, 6),
        "tool_calls": tool_count,
        "_meta": {
            "wall_ms": elapsed_ms,
            "mcp_calls": mcp_calls,
            "web_calls": web_calls,
            "tokens": int(usage.get("total_tokens") or 0),
        },
    }


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bench", default=str(ROOT / "data/bench/v1-dev.jsonl"))
    ap.add_argument("--ids", default="", help="Comma-separated case IDs; empty = ALL cases")
    ap.add_argument("--model", default="gemini-4-hydrogen-medium")
    ap.add_argument("--modes", default="web_search,lex7_mcp")
    ap.add_argument("--out-dir", default=str(ROOT / "data/bench/runs-cli-dev"))
    ap.add_argument("--workers", type=int, default=3)
    ap.add_argument("--timeout", type=int, default=150)
    ap.add_argument("--fresh", action="store_true")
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
    modes = [m.strip() for m in args.modes.split(",") if m.strip()]

    with tempfile.TemporaryDirectory(prefix="lex7-agy-sandbox-") as tmp:
        tmp_path = Path(tmp)
        for mode in modes:
            ws = setup_mode_workspace(tmp_path, mode)
            safe_model = args.model.replace("/", "_")
            safe_mode = mode.replace("+", "_plus_")
            out_file = out_dir / f"agy_{safe_model}__{safe_mode}.jsonl"
            done_ids = set()
            if args.fresh:
                out_file.unlink(missing_ok=True)
            elif out_file.exists():
                for line in out_file.read_text(encoding="utf-8").splitlines():
                    if line.strip():
                        done_ids.add(json.loads(line)["case_id"])
            todo = [c for c in selected if c["id"] not in done_ids]
            print(
                f"\n=== Running agy/{args.model} ({mode}) on {len(todo)}/{len(selected)} cases (workers={args.workers}) ===",
                flush=True,
            )
            with open(out_file, "a", encoding="utf-8") as wf:
                with ThreadPoolExecutor(max_workers=args.workers) as pool:
                    futs = {
                        pool.submit(run_one, c, args.model, mode, ws, args.timeout): c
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
                        meta = rec.pop("_meta", {})
                        with write_lock:
                            wf.write(json.dumps(rec, ensure_ascii=False) + "\n")
                            wf.flush()
                        print(
                            f"  [{done_n}/{len(todo)} {c['id']}] {rec['latency_ms']}ms | mcp={meta.get('mcp_calls', 0)} web={meta.get('web_calls', 0)} | tok={meta.get('tokens', 0)} | est=${rec['cost_usd']:.4f}",
                            flush=True,
                        )

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
