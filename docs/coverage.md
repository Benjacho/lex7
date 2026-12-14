# Coverage: what lex7 knows exists and what it has text for

The article index holds the full text of a small, verified set of norms. The norm catalog holds
one line for every norm SPIJ lists, with no text. Together they let lex7 give three different
answers where it used to give one:

| The citation names | Answer | Reason code |
| --- | --- | --- |
| a norm whose articles are indexed | the article, checked | (verified) |
| a norm SPIJ lists, with no text in lex7 | it exists; the article cannot be checked here | `norm_without_text` |
| a number past the last one SPIJ lists for that kind | no such norm had been issued: check the number | `norm_not_listed` |
| a norm named without a number, of a kind the catalog does not hold, or with a number the catalog cannot settle | lex7 cannot tell | `norm_not_in_index` |

## Levels

Every norm in the catalog has a level. A norm moves up on its own; one that fails a check stays
where it is and blocks nothing else.

| Level | The index holds | Source |
| --- | --- | --- |
| 0 | kind, number, title, publication date, issuer, SPIJ set | SPIJ search listing |
| 1 | level 0, plus whether it is in force and what repealed it | reserved |
| 2 | its articles, read from SPIJ with the leyes-pe reader | `scripts/spij-texts.py` |
| 3 | articles checked by leyes-pe | leyes-pe release |

SPIJ keeps two sets: `vigente` and `historico`, where it files norms it treats as no longer in
force. It files many norms in both (17,295 of the 72,841 kind-and-number pairs of the catalog),
so lex7 reports a norm as `historico` only when it is in no other set (1,902 pairs). That is a
strong hint that the norm was repealed. `vigente` is not proof that a norm is in force: repealed
norms are found there too.

## Texts read from SPIJ

leyes-pe holds 85 norms, which it also models and cross-checks. `scripts/spij-texts.py` adds text
for norms it lacks, and for the parts of its norms that SPIJ keeps in another document. It reads
them with the leyes-pe reader, pinned by checksum, so the text is read exactly as leyes-pe would
read it. Nothing else of leyes-pe runs on these articles, and lex7 says so:

- An answer built on one carries `text_level: read`, and its `spij_url` is the document the
  article was read from. An article leyes-pe verified carries no `text_level`.
- A norm whose whole text was read is level 2 in the catalog. A norm of leyes-pe that only gains
  articles stays at level 3; its read articles are marked one by one.

`data/texts/norms.json` declares each norm, the SPIJ documents its text comes from, and the
number of its last article. A norm either is new or extends one of leyes-pe; an extension says
which articles its document stands for (a range, or a list), and only those are replaced.

```sh
scripts/spij-texts.py fetch --raw <dir>
scripts/spij-texts.py build --raw <dir> --reader <leyes-pe>/py --out <dir>
```

`build` refuses to write unless every norm reads whole: no article read twice, none in force
without text, no number missing below the last, and a last article equal to the one declared. It
writes `spij-texts.jsonl`, one article per line, and `spij-texts.manifest.json`, with the SHA-256
of every SPIJ document it read and of its own output. The manifest is committed in `data/texts/`;
the articles are a release asset pinned in `data/texts/texts.lock`, which
`scripts/build-index.sh` downloads and verifies.

What the texts hold today:

| Norm | Why | Articles read |
| --- | --- | --- |
| Ley 29497, Nueva Ley Procesal del Trabajo | new | 73 |
| D.S. 011-2019-JUS, TUO of Ley 27584 (proceso contencioso administrativo) | new | 49 |
| D.S. 017-93-JUS, TUO of the Ley Orgánica del Poder Judicial | new; SPIJ files its text as an annex (`H759647`) apart from the decree | 323 |
| Ley 26872, Ley de Conciliación | new | 51 |
| Código Penal, articles 201 to 452 | SPIJ splits it in two documents; leyes-pe reads the first | 369 |
| D.S. 003-97-TR, articles 97 to 106 | repealed with their title | 10 |
| Código Civil, articles 659 and 659-F | SPIJ prints `Artículo 659 F.-`; leyes-pe read it as 659 | 2 |
| Código Procesal Civil, articles 647 and 647-A | SPIJ prints `Artículo 647 A.-`; leyes-pe read it as 647 | 2 |

The reader leaves out an article repealed together with its title or chapter, because SPIJ shows
it in italics like any superseded text. Where the note under the heading says the title or
chapter was repealed, `build` adds its articles as repealed, with that note as their text.

The preregistered benchmark is drawn from leyes-pe alone. For an index with texts,
`scripts/build-index.sh` also writes `base.sqlite`, the index of the leyes-pe snapshot with
nothing added, and `scripts/index-gate.sh` regenerates the benchmark from it. Grade the stored
runs against `base.sqlite` too: an answer that cites an article the texts corrected is graded
differently against the full index.

## Building the catalog

```sh
scripts/spij-catalog.py fetch --pages pages/          # walks the SPIJ search; resumable
scripts/spij-catalog.py build --pages pages/ --out data/catalog/
```

`build` refuses to write unless every kind was walked in both of SPIJ's sets and has exactly as
many norms as SPIJ declared for it, so the catalog is complete for the kinds it names. The index
only trusts a kind the manifest records for both sets. The catalog is dated by its oldest page.
It writes:

- `spij-catalog.jsonl`: one norm per line, sorted, so the same pages always give the same bytes.
  Not in git.
- `spij-catalog.manifest.json`: the count SPIJ declared and the count fetched, per kind and set,
  and the SHA-256 of the catalog. In git: it says which catalog an index must be built from.

The catalog is published as the asset of a `catalog-YYYY-MM-DD` release, and
`data/catalog/catalog.lock` says which one. `scripts/build-index.sh` downloads it, checks it
against the SHA-256 in the manifest and puts it in the index; `scripts/index-gate.sh` rejects an
index without it. To build with another catalog, set `CATALOG_DIR`, or pass `--catalog <DIR>` to
`lex7-mcp ingest`. An index built without a catalog answers as before.

To publish a new catalog: run `fetch` and `build`, create the release with `spij-catalog.jsonl`,
and commit the new manifest and `catalog.lock` together.

## When lex7 says a norm does not exist

Norms are numbered in order. A number missing in the middle of a numbering is therefore almost
always a norm SPIJ does not list, not a number nobody used: of the leyes numbered 1 to 4999,
SPIJ lists 82%. lex7 says `norm_not_listed` only for a number past the end of its numbering, and
answers `norm_not_in_index` in every other case. All of these must hold:

- **The catalog holds every kind that shares the numbering.** Leyes, leyes orgánicas, leyes de
  reforma constitucional, decretos ley and resoluciones legislativas share one ("Ley 27003" is a
  resolución legislativa). Decretos legislativos have their own. Decretos supremos start again
  every year in every sector, and decretos de urgencia every year.
- **The numbering has few holes**: the catalog holds at least 90% of its numbers (of the last
  500, for a numbering that keeps growing). Otherwise its last number says nothing about where it
  ends. Decretos supremos before 2000 mostly fail this.
- **No norm can have taken the number since the catalog was fetched.** For leyes and decretos
  legislativos, the number must be more than 1,000 past the last one listed. For a yearly
  numbering, the year must have ended at least 60 days before the catalog was fetched, and the
  number must be past the last one by a fifth of it, or by 5 if that is more.
- **A yearly numbering must show where it ends.** SPIJ's listing of a year often stops early (a
  sector renamed mid-year, a year loaded in part), so the numbering must hold at least 10 norms
  and its latest one must have been published in November or later.

The answer carries the evidence: `last_number`, the last number listed in that numbering, and
`as_of`, the day the catalog was fetched.

| Asked for | Answer | Why |
| --- | --- | --- |
| Ley 99999 | `norm_not_listed`, last number 32755 | far past the end |
| Ley 32800 | `norm_not_in_index` | a law passed after the catalog was fetched may have it |
| Ley 31521 | `norm_not_in_index` | missing inside the numbering: SPIJ does not list it |
| Decreto Supremo 450-2019-JUS | `norm_not_listed`, last number 21 | JUS issued 21 that year |
| Decreto Supremo 999-2026-EF | `norm_not_in_index` | 2026 had not ended |
| Decreto Supremo 300-1985-AG | `norm_not_in_index` | SPIJ's listing for that year has holes |
| Decreto Supremo 012-2021-MIDIS | `norm_not_in_index` | SPIJ's listing of that year stops in May |

`get_article` answers these cases as `unverifiable` with the reason, never as an error, and
`resolve_norm` reports `catalog.status: undetermined`.

A number is looked up by its place in its numbering, so "D.S. 055-1999-EF" finds the norm SPIJ
lists as "055-99-EF".

## Which norm a name designates

With a catalog, a name that gives a kind and number is the norm listed under that number,
whatever else its words resemble:

- "Ley 29733, Ley de Protección de Datos Personales" is the law, not the regulation whose title
  repeats those words. The title may come first when it is a law's or a code's ("Código Procesal
  Constitucional de 2004, Ley 28237").
- "D.S. 016-2024-PCM" is not the D.S. 016-2024-JUS the index holds. A decree goes by no other
  name than its number, so one the index does not hold is never matched by resemblance.
- A law's number is also how people cite the text that consolidates it ("Ley 27444" for its
  TUO), so a law the index does not hold is still looked up by name.
- A name that carries a number anywhere else names something else, and the catalog says nothing
  about it: "Reglamento de la Ley 29783", "Decreto Supremo que reglamenta la Ley 29783", "Ley
  que modifica la Ley 29733".

An index without a catalog looks every norm up by name, as before.

The catalog is a picture of one day. It has to be fetched again regularly: a norm newer than the
catalog is `norm_not_in_index` until then, never `norm_not_listed`.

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
| Norms cataloged | 91,139 (91,112 from SPIJ, 27 indexed norms of kinds the catalog does not walk) |
| Norms with text | 85 |
| Norms the indexed articles name | 374 |
| of those, with text | 36 |
| of those, listed without text | 338 |
| of those, not listed | 0 |
| of those, the catalog cannot place | 0 |

Every norm the indexed articles name is a real one, so "not listed" must stay at 0 here: any
other value is a false alarm of the rule above.
