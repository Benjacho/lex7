# Coverage: what lex7 knows exists and what it has text for

The article index holds the full text of a small, verified set of norms. The norm catalog holds
one line for every norm SPIJ lists, with no text. Together they let lex7 give three different
answers where it used to give one:

| The citation names | Answer | Reason code |
| --- | --- | --- |
| a norm whose articles are indexed | the article, checked | (verified) |
| a norm SPIJ lists, with no text in lex7 | it exists; the article cannot be checked here | `norm_without_text` |
| a kind and number SPIJ does not list | no such norm: check the number | `norm_not_listed` |
| a norm named without a number, or of a kind the catalog does not hold | lex7 cannot tell | `norm_not_in_index` |

## Levels

Every norm in the catalog has a level. A norm moves up on its own; one that fails a check stays
where it is and blocks nothing else.

| Level | The index holds | Source |
| --- | --- | --- |
| 0 | kind, number, title, publication date, issuer, SPIJ set | SPIJ search listing |
| 1 | level 0, plus whether it is in force and what repealed it | reserved |
| 2 | level 1, plus its articles, read automatically | reserved |
| 3 | articles checked by leyes-pe | leyes-pe release |

SPIJ keeps two sets and a norm is in exactly one: `vigente` and `historico`, where it files norms
it treats as no longer in force. `historico` is a strong hint that a norm was repealed. `vigente`
is not proof that a norm is in force: repealed norms are found there too.

## Building the catalog

```sh
scripts/spij-catalog.py fetch --pages pages/          # walks the SPIJ search; resumable
scripts/spij-catalog.py build --pages pages/ --out data/catalog/
```

`build` refuses to write unless every kind has exactly as many norms as SPIJ declared for it, so
the catalog is complete for the kinds it names. It writes:

- `spij-catalog.jsonl`: one norm per line, sorted, so the same pages always give the same bytes.
  Not in git.
- `spij-catalog.manifest.json`: the count SPIJ declared and the count fetched, per kind and set,
  and the SHA-256 of the catalog. In git: it says which catalog an index must be built from.

To put it in an index, set `CATALOG_DIR` for `scripts/build-index.sh` (it checks the SHA-256), or
pass `--catalog <DIR>` to `lex7-mcp ingest`. An index built without a catalog answers as before.

## When lex7 says a norm does not exist

Only when the catalog holds every kind the number could be filed under. Leyes, leyes orgánicas,
leyes de reforma constitucional, decretos ley and resoluciones legislativas share one numbering,
so "Ley 27003" is absent only if none of the five has that number. Until all five are in the
catalog, an unknown "Ley N" is `norm_not_in_index`, never `norm_not_listed`.

## Measuring coverage

```sh
lex7-mcp coverage --db data/lex7.sqlite            # the report, as JSON
lex7-mcp coverage --db data/lex7.sqlite --check    # also fails if the catalog is incomplete
```

The report has two measures:

- **By catalog**: per kind and set, how many norms SPIJ declared, how many the catalog holds, and
  how many have text.
- **By citation**: the norms the indexed articles themselves name, split into those with text,
  those listed without text, and those the catalog cannot place, each weighted by how many
  articles name it. `top_missing` ranks the norms without text by that weight: it is the order
  in which adding text pays off, measured without any usage data.

`scripts/index-gate.sh` runs the check on every index that has a catalog.

Baseline on 2026-12-14, index built from leyes-pe `1b22809`:

| Measure | Value |
| --- | --- |
| Norms cataloged | 80,092 (80,065 from SPIJ, 27 indexed norms of kinds the catalog does not walk) |
| Norms with text | 85 |
| Norms the indexed articles name | 376 |
| of those, with text | 36 |
| of those, listed without text | 332 |
| of those, the catalog cannot place | 8 |
