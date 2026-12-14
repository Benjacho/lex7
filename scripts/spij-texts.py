#!/usr/bin/env python3
"""Read the text of norms from SPIJ, for the norms data/texts/norms.json declares.

The index gets most of its text from leyes-pe, which also models and checks it. This script adds
norms leyes-pe does not hold, and the parts of its norms that SPIJ keeps in another document. It
reads them with the leyes-pe reader (py/parse_spij.py), pinned by the checksum norms.json records,
so the text is read exactly as leyes-pe would read it. Nothing else of leyes-pe runs on it: these
articles are read, not verified.

    scripts/spij-texts.py fetch --raw DIR [--norms FILE]
    scripts/spij-texts.py build --raw DIR --reader LEYES_PE/py --out DIR [--norms FILE]

`fetch` downloads every document norms.json names into DIR/<spij id>.json and skips the ones
already there. `build` writes spij-texts.jsonl (one article per line) and
spij-texts.manifest.json, and refuses to write if a norm does not read whole: a repeated article,
an empty one, a number missing below the last, or a last article other than the one declared.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import re
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NORMS = ROOT / "data" / "texts" / "norms.json"
BACK = "https://spijwsii.minjus.gob.pe/spij-ext-back/"
USER_AGENT = "Mozilla/5.0 (research client)"

STRUCT_RE = re.compile(
    r'^[“"«]?\s*(LIBRO|SECCI[ÓO]N|T[ÍI]TULO|CAP[ÍI]TULO|SUBCAP[ÍI]TULO)\s+(?:[IVXLCDM]+|\d+|[ÚU]NIC[OA]|PRELIMINAR)\b',
    re.I,
)
# The note SPIJ puts under a heading when the whole title or chapter was repealed.
BLOCK_REPEAL_RE = re.compile(
    r"^\(\*+\)\s*(Libro|Secci[óo]n|T[íi]tulo|Cap[íi]tulo|Subcap[íi]tulo)\b[^.]{0,60}?\bderogad[oa]\s+por\b", re.I
)


def struct_kind(word: str) -> str:
    return word.upper().translate(str.maketrans("ÁÉÍÓÚ", "AEIOU"))


def call(url: str, payload: dict | None = None, token: str | None = None) -> tuple[int, bytes]:
    headers = {"User-Agent": USER_AGENT}
    data = None
    if payload is not None:
        headers["Content-Type"] = "application/json"
        data = json.dumps(payload).encode()
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(url, data=data, headers=headers, method="POST" if data else "GET")
    try:
        with urllib.request.urlopen(req, timeout=90) as resp:
            return resp.status, resp.read()
    except urllib.error.HTTPError as err:
        return err.code, err.read()


def login() -> str:
    status, body = call(BACK + "authenticate", {"usuario": "spijext", "clave": "password", "tipo": 0})
    if status != 200:
        raise SystemExit(f"SPIJ refused the guest session: HTTP {status}")
    return json.loads(body)["value"]


def documents(declared: dict) -> list[str]:
    seen: list[str] = []
    for norm in declared["norms"]:
        for doc in norm["documents"]:
            if doc["spij_id"] not in seen:
                seen.append(doc["spij_id"])
    return seen


def fetch(declared: dict, raw_dir: Path) -> int:
    raw_dir.mkdir(parents=True, exist_ok=True)
    token = login()
    fetched = 0
    for spij_id in documents(declared):
        path = raw_dir / f"{spij_id}.json"
        if path.exists():
            continue
        for attempt in range(3):
            time.sleep(1.5 + attempt * 5)
            status, body = call(BACK + "api/detallenorma/" + spij_id, token=token)
            if status == 200:
                break
            if status in (401, 403):
                token = login()
        if status != 200:
            raise SystemExit(f"{spij_id}: SPIJ answered HTTP {status}")
        path.write_bytes(body)
        fetched += 1
        print(f"{spij_id}: {len(body)} bytes")
    print(f"{fetched} fetched, {len(documents(declared)) - fetched} already in {raw_dir}")
    return 0


def load_reader(reader_dir: Path, expected_sha256: str):
    path = reader_dir / "parse_spij.py"
    actual = hashlib.sha256(path.read_bytes()).hexdigest()
    if actual != expected_sha256:
        raise SystemExit(
            f"{path} is not the reader norms.json pins: its SHA-256 is {actual}, expected {expected_sha256}"
        )
    spec = importlib.util.spec_from_file_location("parse_spij", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def repealed_with_their_block(reader, html: str, read: set[str]) -> dict[str, str]:
    """Articles SPIJ keeps in italics under a title or chapter whose note says it was repealed.

    The reader leaves them out, because it cannot tell them from other superseded text. Here the
    note names the heading it sits under, so the articles down to the next heading of that rank
    are the repealed ones. Returns each one with the note that repeals it.
    """
    extractor = reader.SpijBlockExtractor()
    extractor.feed(html)
    extractor.close()
    found: dict[str, str] = {}
    stack: list[str] = []
    active: tuple[int, str] | None = None
    for block in extractor.blocks:
        text = block["text"]
        heading = STRUCT_RE.match(text) if len(text) < 100 else None
        if heading:
            kind = struct_kind(heading.group(1))
            if kind in stack:
                del stack[stack.index(kind):]
            stack.append(kind)
            if active is not None and len(stack) - 1 <= active[0]:
                active = None
            continue
        note = BLOCK_REPEAL_RE.match(text)
        if note:
            kind = struct_kind(note.group(1))
            if kind in stack:
                active = (stack.index(kind), text)
            continue
        if active is None or not block["italic"] or not reader.is_strong_heading(text):
            continue
        num = reader.heading_num(text)
        if num and reader.lead_int(num) is not None and num not in read and num not in found:
            found[num] = active[1]
    return found


def selected(doc: dict, num: str, lead: int | None) -> bool:
    if "articles" in doc:
        return num in doc["articles"]
    if "from" in doc or "to" in doc:
        return lead is not None and doc.get("from", 1) <= lead <= doc.get("to", 10**9)
    return True


def read_norm(reader, norm: dict, raw_dir: Path) -> tuple[list[dict], list[dict], list[str]]:
    problems: list[str] = []
    rows: list[dict] = []
    docs: list[dict] = []
    for doc in norm["documents"]:
        path = raw_dir / f"{doc['spij_id']}.json"
        if not path.exists():
            problems.append(f"{norm['id']}: {path} is missing; run fetch")
            continue
        raw_bytes = path.read_bytes()
        raw = json.loads(raw_bytes.decode("utf-8", errors="replace"), strict=False)
        meta = {
            "id": norm["id"], "spij_id": doc["spij_id"], "kind": norm.get("kind", ""), "number": norm.get("number", ""),
            "short_name": norm.get("title", norm["id"]), "status": "inForce", "tier": "national", "aliases": [],
        }
        parsed = reader.parse_norm_html(meta, raw)
        kept = []
        for art in parsed["articles"]:
            if selected(doc, art["num"], reader.lead_int(art["num"])):
                kept.append({
                    "law_id": norm["id"], "art": art["num"], "heading": art.get("header", ""),
                    "status": "repealed" if art["status"] == "repealed" else "in_force",
                    "text": art.get("text", ""), "spij_id": doc["spij_id"],
                })
        by_block = 0
        if "articles" not in doc:
            read = {art["num"] for art in parsed["articles"]}
            for num, note in repealed_with_their_block(reader, raw.get("textoCompleto") or "", read).items():
                if selected(doc, num, reader.lead_int(num)):
                    kept.append({
                        "law_id": norm["id"], "art": num, "heading": f"Artículo {num} (derogado)",
                        "status": "repealed", "text": note, "spij_id": doc["spij_id"],
                    })
                    by_block += 1
        rows.extend(kept)
        docs.append({
            "spij_id": doc["spij_id"],
            **{key: doc[key] for key in ("from", "to", "articles") if key in doc},
            "sha256": hashlib.sha256(raw_bytes).hexdigest(),
            "bytes": len(raw_bytes),
            "published": raw.get("fechaPublicacion"),
            "kind": raw.get("dispositivoLegal"),
            "number": raw.get("codigoNorma"),
            "fetched_at": datetime.fromtimestamp(path.stat().st_mtime, tz=timezone.utc).date().isoformat(),
            "read": len(kept),
            "repealed_with_their_block": by_block,
        })
    return rows, docs, problems


def check_norm(reader, norm: dict, rows: list[dict]) -> list[str]:
    problems: list[str] = []
    nid = norm["id"]
    nums = [row["art"] for row in rows]
    repeated = sorted({num for num in nums if nums.count(num) > 1})
    if repeated:
        problems.append(f"{nid}: read more than once: {', '.join(repeated)}")
    empty = [row["art"] for row in rows if row["status"] == "in_force" and not row["text"].strip()]
    if empty:
        problems.append(f"{nid}: in force with no text: {', '.join(empty)}")
    listed = [doc["articles"] for doc in norm["documents"] if "articles" in doc]
    if listed:
        missing = sorted(set(sum(listed, [])) - set(nums))
        if missing:
            problems.append(f"{nid}: declared but not read: {', '.join(missing)}")
        return problems
    leads = {lead for lead in (reader.lead_int(num) for num in nums) if lead is not None}
    if not leads:
        return problems + [f"{nid}: no numbered article was read"]
    first = min((doc.get("from", 1) for doc in norm["documents"]), default=1)
    absent = {int(num) for num in norm.get("absent", {})}
    gaps = [n for n in range(first, max(leads) + 1) if n not in leads and n not in absent]
    if gaps:
        problems.append(f"{nid}: numbers missing below the last article: {', '.join(map(str, gaps))}")
    stale = sorted(absent & leads)
    if stale:
        problems.append(f"{nid}: declared absent but read: {', '.join(map(str, stale))}")
    if max(leads) != norm["last"]:
        problems.append(f"{nid}: the last article read is {max(leads)}, norms.json declares {norm['last']}")
    return problems


def build(declared: dict, raw_dir: Path, reader_dir: Path, out_dir: Path) -> int:
    reader = load_reader(reader_dir, declared["reader"]["sha256"])
    problems: list[str] = []
    all_rows: list[dict] = []
    norms: list[dict] = []
    seen_ids: set[str] = set()
    for norm in declared["norms"]:
        if norm["id"] in seen_ids:
            problems.append(f"{norm['id']}: declared twice")
            continue
        seen_ids.add(norm["id"])
        rows, docs, found = read_norm(reader, norm, raw_dir)
        problems.extend(found)
        if found:
            continue
        problems.extend(check_norm(reader, norm, rows))
        all_rows.extend(rows)
        entry = {key: norm[key] for key in ("id", "spij_id", "kind", "number", "title", "short", "aliases") if key in norm}
        entry.update({
            "extends": bool(norm.get("extends")),
            "why": norm.get("why", ""),
            "last": norm.get("last"),
            "absent": norm.get("absent", {}),
            "documents": docs,
            "articles": len(rows),
            "in_force": sum(1 for row in rows if row["status"] == "in_force"),
            "repealed": sum(1 for row in rows if row["status"] == "repealed"),
        })
        norms.append(entry)
    if problems:
        for problem in problems:
            print(f"PROBLEM  {problem}", file=sys.stderr)
        print(f"Nothing written: {len(problems)} problem(s).", file=sys.stderr)
        return 1

    payload = "".join(json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n" for row in all_rows).encode("utf-8")
    fetched = [doc["fetched_at"] for norm in norms for doc in norm["documents"]]
    manifest = {
        "source": "MINJUSDH SPIJ (https://spij.minjus.gob.pe), read with the leyes-pe reader",
        "fetched_at": min(fetched),
        "reader": declared["reader"],
        "articles_sha256": hashlib.sha256(payload).hexdigest(),
        "articles": len(all_rows),
        "norms": norms,
    }
    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / "spij-texts.jsonl").write_bytes(payload)
    (out_dir / "spij-texts.manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    for norm in norms:
        by_block = sum(doc["repealed_with_their_block"] for doc in norm["documents"])
        print(
            f"{norm['id']:16s} {'extends' if norm['extends'] else 'new':7s} articles={norm['articles']:4d} "
            f"in_force={norm['in_force']:4d} repealed={norm['repealed']:3d} (with their block: {by_block})"
        )
    print(f"{len(all_rows)} articles of {len(norms)} norms written to {out_dir}")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    for name in ("fetch", "build"):
        cmd = sub.add_parser(name)
        cmd.add_argument("--norms", type=Path, default=NORMS)
        cmd.add_argument("--raw", type=Path, required=True)
        if name == "build":
            cmd.add_argument("--reader", type=Path, required=True)
            cmd.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    declared = json.loads(args.norms.read_text(encoding="utf-8"))
    if args.command == "fetch":
        return fetch(declared, args.raw)
    return build(declared, args.raw, args.reader, args.out)


if __name__ == "__main__":
    raise SystemExit(main())
