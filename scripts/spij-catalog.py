#!/usr/bin/env python3
"""Build the catalog of Peruvian norms that SPIJ lists: one line per norm, with no article text.

    scripts/spij-catalog.py fetch --pages DIR            walk the SPIJ search, one page file at a time
    scripts/spij-catalog.py build --pages DIR --out DIR  check the pages and write the catalog

`fetch` is resumable: a page already on disk is not requested again. `build` reads only the pages
and fails unless every kind has exactly as many norms as SPIJ said it holds, so the catalog is
complete for the kinds it names or it is not written. It writes `spij-catalog.jsonl` (sorted, so
the same pages always give the same bytes) and `spij-catalog.manifest.json` (per-kind counts as
SPIJ declared them, and the SHA-256 of the catalog).

SPIJ keeps two sets of norms, and a norm is in exactly one: the current one (`vigente`) and the
one it files as no longer in force (`historico`). Both are walked.

Uses only the standard library. The search is the one behind https://spij.minjus.gob.pe, opened
with the guest session that site itself uses.
"""

from __future__ import annotations

import argparse
import hashlib
import html
import json
import re
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

SEARCH = "https://spijwsii.minjus.gob.pe/spij-ext-solr/"
USER_AGENT = "Mozilla/5.0 (compatible; norm-catalog)"
PAGE_SIZE = 1000
DELAY_SECONDS = 1.5
FUNDS = {"vigente": False, "historico": True}

# Leyes, decretos ley, resoluciones legislativas and leyes de reforma constitucional share one
# numbering, so a number of that series is missing from the catalog only if none of them has it.
DEFAULT_KINDS = [
    "LEY",
    "LEY ORGANICA",
    "LEY DE REFORMA CONSTITUCIONAL",
    "RESOLUCION LEGISLATIVA",
    "DECRETO LEY",
    "DECRETO LEGISLATIVO",
    "DECRETO DE URGENCIA",
    "DECRETO SUPREMO",
]


def slug(kind: str) -> str:
    return kind.lower().replace(" ", "-")


def post(url: str, payload: dict, token: str | None = None) -> tuple[int, bytes]:
    headers = {"Content-Type": "application/json", "User-Agent": USER_AGENT}
    if token:
        headers["Authorization"] = "Bearer " + token
    request = urllib.request.Request(url, data=json.dumps(payload).encode(), headers=headers, method="POST")
    try:
        with urllib.request.urlopen(request, timeout=90) as response:
            return response.status, response.read()
    except urllib.error.HTTPError as error:
        return error.code, error.read()


def guest_token() -> str:
    status, body = post(SEARCH + "authenticate", {"usuario": "spijext", "clave": "password"})
    if status != 200:
        raise SystemExit(f"SPIJ refused the guest session: HTTP {status}")
    return json.loads(body)["value"]


def search_payload(kind: str, historical: bool, start: int) -> dict:
    return {
        "tipoNorma": "NR",
        "filtros": {
            "buscarHistorico": historical,
            "busquedaSugerida": False,
            "numeroDispositivoLegal": " ",
            "dispositivoLegal": [kind],
            "tomo": {"id": "", "nombre": ""},
            "materia": {"id": "", "nombre": ""},
            "agrupacion": [],
            "sector": [],
            "subSector": {"id": "", "nombre": ""},
            "orden": "1",
        },
        "facetsSeleccionadas": {"fechaPublicacionGap": {"numero": 10, "unidad": "YEAR"}},
        "textoBusqueda": None,
        "textoSumilla": None,
        "desde": start,
        "hasta": PAGE_SIZE,  # SPIJ reads this as the page size, not as the last position
    }


def read_page(path: Path) -> dict:
    return json.loads(path.read_bytes().decode("utf-8", "replace"), strict=False)


def fetch(pages: Path, kinds: list[str]) -> None:
    token = guest_token()
    requests = 0
    for fund, historical in FUNDS.items():
        folder = pages / fund
        folder.mkdir(parents=True, exist_ok=True)
        for kind in kinds:
            start, total = 0, None
            while total is None or start < total:
                path = folder / f"{slug(kind)}-{start:06d}.json"
                if not path.exists():
                    for attempt in range(4):
                        time.sleep(DELAY_SECONDS + attempt * 4)
                        status, body = post(SEARCH + "api/buscar", search_payload(kind, historical, start), token)
                        requests += 1
                        if status == 200:
                            break
                        if status in (401, 403):
                            token = guest_token()
                    else:
                        raise SystemExit(f"gave up on {kind} ({fund}) at {start}: HTTP {status}")
                    path.write_bytes(body)
                page = read_page(path)
                total = page["totalEncontrados"]
                rows = len(page.get("resultados") or [])
                if rows == 0:
                    break
                start += rows
            print(f"{fund:9s} {kind}: {total}", flush=True)
    print(f"requests: {requests}")


def plain(text: str | None) -> str:
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", " ", text or ""))).strip()


def norm_number(raw: str | None) -> str:
    """'Nº 30933' -> '30933', 'N° 004-2019-JUS' -> '004-2019-JUS'."""
    return re.sub(r"^(?:N[º°o]?\.?|Nro\.?)\s*", "", (raw or "").strip(), flags=re.IGNORECASE).strip()


def build(pages: Path, out: Path, kinds: list[str]) -> None:
    rows: dict[str, dict] = {}
    counts: list[dict] = []
    # The catalog is as old as its oldest page: a later date could count a year as finished
    # before its last norms were listed.
    oldest = float("inf")
    problems: list[str] = []
    names = {slug(kind): kind for kind in kinds}
    for fund in FUNDS:
        by_kind: dict[str, list[Path]] = {}
        for path in sorted((pages / fund).glob("*.json")):
            by_kind.setdefault(path.name.rsplit("-", 1)[0], []).append(path)
        # Every kind must have been walked in both sets, even where SPIJ has nothing.
        for missing in sorted(set(names) - set(by_kind)):
            problems.append(f"{names[missing]} ({fund}): no pages")
        for kind_slug, paths in sorted(by_kind.items()):
            declared, fetched, kind = None, 0, names.get(kind_slug, kind_slug)
            for path in paths:
                oldest = min(oldest, path.stat().st_mtime)
                page = read_page(path)
                declared = page["totalEncontrados"] if declared is None else declared
                for result in page.get("resultados") or []:
                    kind = result["dispositivoLegal"]
                    fetched += 1
                    if result["id"] in rows:
                        problems.append(f"{result['id']} is listed twice")
                    rows[result["id"]] = {
                        "spij_id": result["id"],
                        "kind": kind,
                        "number": norm_number(result.get("codigoNorma")),
                        "title": plain(result.get("sumilla")),
                        "published": result.get("fechaPublicacion") or None,
                        "issuer": (result.get("sector") or "").strip(),
                        "fund": fund,
                    }
            if declared != fetched:
                problems.append(f"{kind} ({fund}): SPIJ declares {declared}, the pages hold {fetched}")
            counts.append({"kind": kind, "fund": fund, "declared": declared, "fetched": fetched})
    if not rows:
        problems.append(f"no pages under {pages}")
    if problems:
        raise SystemExit("catalog not written:\n  " + "\n  ".join(problems))

    ordered = sorted(rows.values(), key=lambda row: (row["kind"], row["fund"], row["spij_id"]))
    body = "".join(json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n" for row in ordered).encode("utf-8")
    out.mkdir(parents=True, exist_ok=True)
    (out / "spij-catalog.jsonl").write_bytes(body)
    manifest = {
        "source": "MINJUSDH SPIJ (https://spij.minjus.gob.pe), search listing",
        "fetched_at": datetime.fromtimestamp(oldest, tz=timezone.utc).strftime("%Y-%m-%d"),
        "norms": len(ordered),
        "sha256": hashlib.sha256(body).hexdigest(),
        "kinds": counts,
    }
    (out / "spij-catalog.manifest.json").write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(f"{len(ordered)} norms, sha256 {manifest['sha256']}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    fetch_cmd = commands.add_parser("fetch", help="walk the SPIJ search and save its pages")
    fetch_cmd.add_argument("--pages", type=Path, required=True)
    fetch_cmd.add_argument("--kind", action="append", help="a SPIJ norm kind; repeatable")
    build_cmd = commands.add_parser("build", help="check the saved pages and write the catalog")
    build_cmd.add_argument("--pages", type=Path, required=True)
    build_cmd.add_argument("--out", type=Path, required=True)
    build_cmd.add_argument("--kind", action="append", help="a SPIJ norm kind; repeatable")
    args = parser.parse_args()
    if args.command == "fetch":
        fetch(args.pages, args.kind or DEFAULT_KINDS)
    else:
        build(args.pages, args.out, args.kind or DEFAULT_KINDS)
    return 0


if __name__ == "__main__":
    sys.exit(main())
