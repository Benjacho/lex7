//! The catalog of norms SPIJ lists, whether or not the index holds their text.
//!
//! The catalog answers one question the article index cannot: does this norm exist? It is built
//! by `scripts/spij-catalog.py`, which writes one line per norm and a manifest with the number of
//! norms SPIJ declares for each kind.
//!
//! Norms are numbered in order, so a number missing in the middle of a series is almost always a
//! norm SPIJ does not list, not one that was never issued. The catalog says "no such norm" only
//! for a number past the end of its series, and only when it holds every kind sharing that
//! numbering, the series has few holes, and no norm could have been added to it since the
//! catalog was fetched.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::OnceLock;

use anyhow::{Context, Result, bail};
use regex::Regex;
use rusqlite::{Transaction, params};
use serde_json::Value;

use crate::model::{
    CatalogInfo, CatalogNorm, CitedCoverage, CoverageReport, KindCoverage, MissingNorm, TextsInfo,
};
use crate::store::{LexStore, SPIJ_BASE, normalize_text};

/// Text indexed and checked by leyes-pe.
pub const LEVEL_VERIFIED: u8 = 3;
/// Text read from SPIJ with the leyes-pe reader; nothing else of leyes-pe ran on it.
pub const LEVEL_TEXT: u8 = 2;
/// Known to exist, nothing else.
pub const LEVEL_LISTED: u8 = 0;

const LEY: &str = "LEY";
const LEY_ORGANICA: &str = "LEY ORGANICA";
const LEY_REFORMA: &str = "LEY DE REFORMA CONSTITUCIONAL";
const RESOLUCION_LEGISLATIVA: &str = "RESOLUCION LEGISLATIVA";
const DECRETO_LEY: &str = "DECRETO LEY";
const DECRETO_LEGISLATIVO: &str = "DECRETO LEGISLATIVO";
const DECRETO_URGENCIA: &str = "DECRETO DE URGENCIA";
const DECRETO_SUPREMO: &str = "DECRETO SUPREMO";

/// The kinds numbered in the series a "Ley N" belongs to: a number is free only if none has it.
const LEY_SERIES: &[&str] = &[
    LEY,
    LEY_ORGANICA,
    LEY_REFORMA,
    DECRETO_LEY,
    RESOLUCION_LEGISLATIVA,
];

/// The name of the numbering leyes share with the other kinds of `LEY_SERIES`.
const LEY_NUMBERING: &str = "LEY";
/// How far past the last number of a series that is still growing a number must be before the
/// catalog says it was never issued: more than the norms of several years.
const GROWING_SERIES_MARGIN: i64 = 1000;
/// The share of its numbers a series must hold for its last one to be taken as its end.
const DENSE_SERIES: f64 = 0.9;
/// A year's numbering with fewer norms than this says nothing about where it ends.
const YEARLY_SERIES_MIN: i64 = 10;
/// How long after a year ends its last norms may take to reach SPIJ's listing.
const LISTING_LAG: &str = "-60 days";

/// The kinds a number may be filed under.
type Kinds = &'static [&'static str];
/// A number as an article wrote it, and the (law, article) pairs that name it.
type NamedBy = (String, HashSet<(String, String)>);

/// What the catalog says about a norm named in a text.
#[derive(Debug, Clone, PartialEq)]
pub enum CatalogLookup {
    /// SPIJ lists it; the best match comes first.
    Listed(Vec<CatalogNorm>),
    /// The number is past the last one SPIJ listed for its kind on `as_of`, the day the catalog
    /// was fetched: no such norm had been issued.
    NotListed {
        kind: String,
        number: String,
        last_number: i64,
        as_of: String,
    },
    /// The name carries a kind and number the catalog cannot settle: a kind it does not hold in
    /// full, a number missing inside its numbering (a norm SPIJ does not list), or one a newer
    /// norm may have taken since `as_of`.
    Undetermined {
        kind: String,
        number: String,
        as_of: String,
    },
    /// The name carries no kind and number, or the index has no catalog.
    Unknown,
}

impl CatalogLookup {
    /// Whether the name is the kind and number of a decree. No other norm goes by those, so
    /// the catalog's answer is final. A law's number is also how people cite the text that
    /// consolidates it ("Ley 27444" for its TUO), so a law not in the index is still looked up
    /// by name.
    pub fn names_a_decree(&self) -> bool {
        let kind = match self {
            CatalogLookup::Listed(found) => found.first().map(|norm| norm.kind.as_str()),
            CatalogLookup::NotListed { kind, .. } | CatalogLookup::Undetermined { kind, .. } => {
                Some(kind.as_str())
            }
            CatalogLookup::Unknown => None,
        };
        kind.is_some_and(|kind| {
            [DECRETO_SUPREMO, DECRETO_URGENCIA, DECRETO_LEGISLATIVO].contains(&kind)
        })
    }
}

/// A kind and number read from a text, with the kinds the number may be filed under.
#[derive(Debug, Clone, PartialEq)]
struct Designation {
    kinds: Kinds,
    number: String,
    start: usize,
    end: usize,
}

struct DesignationPatterns {
    by_priority: Vec<(Regex, Kinds)>,
}

fn designation_patterns() -> &'static DesignationPatterns {
    static PATTERNS: OnceLock<DesignationPatterns> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        // "N°", "Nº", "N.°", "No.", "Nro." or nothing at all.
        const NUM: &str = r"(?:n(?:ro)?\.?\s*[°ºo]?\.?\s*)?";
        let build = |head: &str, number: &str| {
            Regex::new(&format!(r"(?i)\b(?:{head})\s*-?\s*{NUM}({number})"))
                .expect("valid designation pattern")
        };
        DesignationPatterns {
            // Longest names first: "Decreto Ley 25475" must not be read as "Ley 25475".
            by_priority: vec![
                (
                    build(
                        r"decretos?\s+supremos?|d\.\s?s\.?|ds",
                        r"\d{1,4}-\d{2,4}-[a-z]{2,12}(?:/[a-z0-9]{1,6})?",
                    ),
                    &[DECRETO_SUPREMO],
                ),
                (
                    build(
                        r"decretos?\s+de\s+urgencia|d\.\s?u\.?|du",
                        r"\d{1,4}-\d{2,4}\b",
                    ),
                    &[DECRETO_URGENCIA],
                ),
                (
                    build(
                        r"decretos?\s+legislativos?|d\.?\s?leg\.?|dleg",
                        r"\d{1,4}\b",
                    ),
                    &[DECRETO_LEGISLATIVO],
                ),
                (
                    build(r"decretos?\s+ley(?:es)?", r"\d{3,5}\b"),
                    &[DECRETO_LEY],
                ),
                // "D.L." is written for both; the number is only filed under one of them.
                (
                    build(r"d\.\s?l\.?|dl", r"\d{2,5}\b"),
                    &[DECRETO_LEGISLATIVO, DECRETO_LEY],
                ),
                (
                    build(r"ley(?:es)?(?:\s+org[aá]nica)?", r"\d{3,5}\b"),
                    LEY_SERIES,
                ),
            ],
        }
    })
}

/// Every kind-and-number designation in a text, in reading order, each stretch read once.
fn designations(text: &str) -> Vec<Designation> {
    let mut found: Vec<Designation> = Vec::new();
    for (pattern, kinds) in &designation_patterns().by_priority {
        for cap in pattern.captures_iter(text) {
            let (Some(whole), Some(number)) = (cap.get(0), cap.get(1)) else {
                continue;
            };
            if found
                .iter()
                .any(|d| whole.start() < d.end && d.start < whole.end())
            {
                continue;
            }
            // "la Ley 2015-2016" names a span of years, not the law 2015.
            let mut after = text[whole.end()..].chars();
            if number.as_str().chars().all(|c| c.is_ascii_digit())
                && matches!(after.next(), Some('-' | '–'))
                && after.next().is_some_and(|c| c.is_ascii_digit())
            {
                continue;
            }
            found.push(Designation {
                kinds,
                number: number.as_str().to_string(),
                start: whole.start(),
                end: whole.end(),
            });
        }
    }
    found.sort_by_key(|d| d.start);
    found
}

/// The norm a name designates: the kind and number the name starts with ("Ley N° 29733, Ley de
/// Protección de Datos Personales"), or the ones that follow the title of a law or code as its
/// own number ("Código Procesal Constitucional de 2004, Ley 28237"). A name that carries a
/// number anywhere else names something else: "Reglamento de la Ley de Seguridad y Salud en el
/// Trabajo, Ley 29783", "Decreto Supremo que reglamenta la Ley 29783", "Ley que modifica la
/// Ley 29733".
fn designation(name: &str) -> Option<Designation> {
    static SHAPES: OnceLock<(Regex, Regex)> = OnceLock::new();
    let (lead, titled) = SHAPES.get_or_init(|| {
        (
            Regex::new(r"^(?:el|la|del|de la|al|a la)?$").expect("valid pattern"),
            Regex::new(r"^(?:el |la )?(?:nuevo |nueva )?(?:codigo|ley)\b").expect("valid pattern"),
        )
    });
    let first = designations(name).into_iter().next()?;
    let before = &name[..first.start];
    let head = normalize_text(before);
    let head = head.trim();
    let own_number = before.trim_end().ends_with([',', '('])
        && titled.is_match(head)
        && !head.starts_with("ley que ")
        && !["reglamento", "tuo", "t u o", "texto unico"]
            .iter()
            .any(|derived| head.contains(derived));
    (lead.is_match(head) || own_number).then_some(first)
}

/// Where a designation that follows an article mention directly sits in the text after it:
/// "… del Decreto Legislativo N° 1341", "… de la Ley 30933".
pub(crate) fn designation_after(text: &str) -> Option<std::ops::Range<usize>> {
    static LINK: OnceLock<Regex> = OnceLock::new();
    let link = LINK
        .get_or_init(|| {
            Regex::new(r"^\s*,?\s*(?i:de\s+la\s+|del\s+|de\s+)").expect("valid pattern")
        })
        .find(text)?;
    let rest = &text[link.end()..];
    let window = rest
        .char_indices()
        .nth(120)
        .map_or(rest, |(cut, _)| &rest[..cut]);
    designations(window)
        .into_iter()
        .find(|d| d.start == 0)
        .map(|d| link.end()..link.end() + d.end)
}

/// The form a number is looked up by: "Nº 004-2019-JUS" and "4-2019-jus" are the same norm.
pub fn number_key(raw: &str) -> String {
    let core = raw
        .trim()
        .split(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("");
    let mut parts = core.split('-');
    let first = parts.next().unwrap_or("").trim_start_matches('0');
    let mut key = if first.is_empty() && !core.is_empty() {
        "0".to_string()
    } else {
        first.to_uppercase()
    };
    for part in parts {
        key.push('-');
        key.push_str(&part.to_uppercase());
    }
    key
}

/// The numbering a norm belongs to and its place in it. Leyes share one numbering with the other
/// kinds of `LEY_SERIES`, decretos legislativos have their own, and decretos supremos and de
/// urgencia start again every year (the supremos, in every sector): "055-99-EF" is the 55th of
/// "DECRETO SUPREMO|1999|EF". `None` for a number written in a form that carries no order.
fn series_of(kind: &str, number: &str) -> Option<(String, i64)> {
    static YEARLY: OnceLock<Regex> = OnceLock::new();
    let yearly = YEARLY.get_or_init(|| {
        Regex::new(r"^(\d{1,4})-(\d{4}|\d{2})(?:-([A-Za-zÑñ]+))?").expect("valid pattern")
    });
    let core = number
        .trim()
        .split(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("");
    let (series, seq) = if LEY_SERIES.contains(&kind) || kind == DECRETO_LEGISLATIVO {
        if core.is_empty() || core.len() > 6 || !core.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let name = if kind == DECRETO_LEGISLATIVO {
            kind
        } else {
            LEY_NUMBERING
        };
        (name.to_string(), core.parse::<i64>().ok()?)
    } else if kind == DECRETO_SUPREMO || kind == DECRETO_URGENCIA {
        let parts = yearly.captures(core)?;
        let year: i64 = parts[2].parse().ok()?;
        // Two-digit years were written until 2001.
        let year = match year {
            0..=29 => 2000 + year,
            30..=99 => 1900 + year,
            _ => year,
        };
        let name = match (kind == DECRETO_SUPREMO, parts.get(3)) {
            (true, Some(sector)) => format!("{kind}|{year}|{}", sector.as_str().to_uppercase()),
            (false, None) if parts[0].len() == core.len() => format!("{kind}|{year}"),
            _ => return None,
        };
        (name, parts[1].parse::<i64>().ok()?)
    } else {
        return None;
    };
    (seq >= 1).then_some((series, seq))
}

/// Load the catalog written by `scripts/spij-catalog.py` and mark the norms whose text is indexed.
pub(crate) fn ingest_catalog(tx: &Transaction<'_>, dir: &Path) -> Result<()> {
    let manifest_path = dir.join("spij-catalog.manifest.json");
    let manifest: Value = serde_json::from_str(
        &fs::read_to_string(&manifest_path)
            .with_context(|| format!("missing {}", manifest_path.display()))?,
    )?;
    let rows_path = dir.join("spij-catalog.jsonl");
    let rows =
        File::open(&rows_path).with_context(|| format!("missing {}", rows_path.display()))?;

    let mut insert = tx.prepare(
        "INSERT INTO norms (spij_id, kind, number, number_key, title, published, issuer, fund, level, law_id, series, seq)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, ?10, ?11)",
    )?;
    let mut loaded = 0i64;
    for line in BufReader::new(rows).lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let row: Value = serde_json::from_str(&line)?;
        let text = |key: &str| row[key].as_str().unwrap_or("").to_string();
        let (kind, number) = (text("kind"), text("number"));
        let (series, seq) = series_of(&kind, &number).unzip();
        insert.execute(params![
            text("spij_id"),
            kind,
            number,
            number_key(&number),
            text("title"),
            row["published"].as_str(),
            text("issuer"),
            text("fund"),
            LEVEL_LISTED,
            series,
            seq,
        ])?;
        loaded += 1;
    }
    drop(insert);
    let declared = manifest["norms"].as_i64().unwrap_or(-1);
    if loaded != declared {
        bail!("the catalog holds {loaded} norms, its manifest declares {declared}");
    }

    let mut insert_kind = tx.prepare(
        "INSERT INTO catalog_kinds (kind, fund, declared, fetched) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for kind in manifest["kinds"].as_array().into_iter().flatten() {
        insert_kind.execute(params![
            kind["kind"].as_str().unwrap_or(""),
            kind["fund"].as_str().unwrap_or(""),
            kind["declared"].as_i64().unwrap_or(0),
            kind["fetched"].as_i64().unwrap_or(0),
        ])?;
    }
    drop(insert_kind);

    // The norms of the index: the ones SPIJ lists get their level, the rest (the Constitution,
    // ordinances, kinds the catalog does not walk) are added so every indexed norm is counted.
    tx.execute(
        "UPDATE norms SET level = ?1, law_id = (SELECT id FROM laws WHERE laws.spij_id = norms.spij_id)
         WHERE spij_id IN (SELECT spij_id FROM laws)",
        params![LEVEL_VERIFIED],
    )?;
    tx.execute(
        "UPDATE norms SET level = ?1
         WHERE law_id IN (SELECT law_id FROM read_norms WHERE extends = 0)",
        params![LEVEL_TEXT],
    )?;
    let unlisted: Vec<(String, String, String, String)> = tx
        .prepare(
            "SELECT id, spij_id, title, status FROM laws
             WHERE spij_id != '' AND spij_id NOT IN (SELECT spij_id FROM norms)",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut insert_law = tx.prepare(
        "INSERT INTO norms (spij_id, kind, number, number_key, title, published, issuer, fund, level, law_id, series, seq)
         VALUES (?1, ?2, ?3, ?4, ?5, NULL, '', ?6, ?7, ?8, ?9, ?10)",
    )?;
    for (id, spij_id, title, status) in unlisted {
        let (prefix, number) = id.split_once('-').unwrap_or((id.as_str(), ""));
        let kind = match prefix {
            "CON" => "CONSTITUCION",
            "RM" => "RESOLUCION MINISTERIAL",
            "OR" => "ORDENANZA REGIONAL",
            "DS" => DECRETO_SUPREMO,
            "DL" => DECRETO_LEGISLATIVO,
            "LEY" => LEY,
            other => other,
        };
        let fund = if status == "repealed" {
            "historico"
        } else {
            "vigente"
        };
        let (series, seq) = series_of(kind, number).unzip();
        insert_law.execute(params![
            spij_id,
            kind,
            number,
            number_key(number),
            title,
            fund,
            LEVEL_VERIFIED,
            id,
            series,
            seq,
        ])?;
    }
    drop(insert_law);

    let mut meta = tx.prepare("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)")?;
    meta.execute(params![
        "catalog_fetched_at",
        manifest["fetched_at"].as_str().unwrap_or("")
    ])?;
    meta.execute(params![
        "catalog_sha256",
        manifest["sha256"].as_str().unwrap_or("")
    ])?;
    meta.execute(params!["catalog_norms", loaded.to_string()])?;
    Ok(())
}

impl LexStore {
    /// Whether the index was built with a catalog.
    pub(crate) fn has_catalog(&self) -> bool {
        !self.catalog_kinds().is_empty()
    }

    /// The kinds the catalog walked in full, in both of SPIJ's sets. Empty for an index built
    /// without a catalog.
    fn catalog_kinds(&self) -> HashSet<String> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT kind FROM catalog_kinds GROUP BY kind HAVING count(DISTINCT fund) = 2",
        ) else {
            return HashSet::new();
        };
        stmt.query_map([], |r| r.get::<_, String>(0))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    /// What SPIJ lists under the kind and number a name carries ("Ley N° 30933",
    /// "D.S. 004-2019-JUS", "Decreto Legislativo 1341").
    pub fn catalog_lookup(&self, name: &str) -> CatalogLookup {
        let Some(designation) = designation(name) else {
            return CatalogLookup::Unknown;
        };
        let covered = self.catalog_kinds();
        if covered.is_empty() {
            return CatalogLookup::Unknown;
        }
        self.place(designation.kinds, &designation.number, &covered)
            .unwrap_or(CatalogLookup::Unknown)
    }

    /// Where a kind and number stand in the catalog.
    fn place(
        &self,
        kinds: Kinds,
        number: &str,
        covered: &HashSet<String>,
    ) -> Result<CatalogLookup> {
        let found = self.catalog_norms(kinds, number)?;
        if !found.is_empty() {
            return Ok(CatalogLookup::Listed(found));
        }
        let as_of = self.catalog_fetched_at().unwrap_or_default();
        let undetermined = CatalogLookup::Undetermined {
            kind: kinds[0].to_string(),
            number: number.to_string(),
            as_of: as_of.clone(),
        };
        if !kinds.iter().all(|kind| covered.contains(*kind)) {
            return Ok(undetermined);
        }
        // Every numbering the number could belong to must have ended before it.
        let mut last_number = None;
        let mut checked = HashSet::new();
        for kind in kinds {
            let Some((series, seq)) = series_of(kind, number) else {
                return Ok(undetermined);
            };
            if !checked.insert(series.clone()) {
                continue;
            }
            let Some(last) = self.series_ended_before(&series, seq)? else {
                return Ok(undetermined);
            };
            last_number.get_or_insert(last);
        }
        let Some(last_number) = last_number else {
            return Ok(undetermined);
        };
        Ok(CatalogLookup::NotListed {
            kind: kinds[0].to_string(),
            number: number.to_string(),
            last_number,
            as_of,
        })
    }

    fn catalog_fetched_at(&self) -> Option<String> {
        self.conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'catalog_fetched_at'",
                [],
                |r| r.get(0),
            )
            .ok()
    }

    /// The last number of a series, when `seq` lies so far past it that no norm had that number
    /// on the day the catalog was fetched. `None` when the catalog cannot tell: it has no norm of
    /// the series, the series has too many holes for its last number to mark its end, the number
    /// is inside it or just past it, or its year was still open.
    fn series_ended_before(&self, series: &str, seq: i64) -> Result<Option<i64>> {
        let last: Option<i64> = self.conn.query_row(
            "SELECT max(seq) FROM norms WHERE series = ?1",
            params![series],
            |r| r.get(0),
        )?;
        let Some(last) = last else {
            return Ok(None);
        };
        let held = |from: i64| -> Result<i64> {
            Ok(self.conn.query_row(
                "SELECT count(DISTINCT seq) FROM norms WHERE series = ?1 AND seq >= ?2",
                params![series, from],
                |r| r.get(0),
            )?)
        };
        let dense = |held: i64, of: i64| held as f64 >= DENSE_SERIES * of as f64;

        let year = series
            .split('|')
            .nth(1)
            .and_then(|year| year.parse::<i64>().ok());
        let Some(year) = year else {
            // A numbering that keeps growing: judged by its latest stretch.
            let stretch = last.min(500);
            let ended =
                dense(held(last - stretch + 1)?, stretch) && seq > last + GROWING_SERIES_MARGIN;
            return Ok(ended.then_some(last));
        };
        // A year's numbering is closed once the catalog was fetched well after the year ended.
        let closed_before: Option<i64> = self.conn.query_row(
            "SELECT CAST(strftime('%Y', date(value, ?1)) AS INTEGER) FROM meta WHERE key = 'catalog_fetched_at'",
            params![LISTING_LAG],
            |r| r.get(0),
        )?;
        // SPIJ's listing of a year often stops early (a sector renamed, a year loaded in part):
        // its last number marks the end only if the listing reaches the last months of the year.
        let latest: Option<String> = self.conn.query_row(
            "SELECT max(published) FROM norms WHERE series = ?1",
            params![series],
            |r| r.get(0),
        )?;
        let reaches_year_end =
            latest.is_some_and(|day| day.as_str() >= format!("{year}-11-01").as_str());
        let ended = closed_before.is_some_and(|open_year| year < open_year)
            && last >= YEARLY_SERIES_MIN
            && reaches_year_end
            && dense(held(1)?, last)
            && seq > last + (last / 5).max(5);
        Ok(ended.then_some(last))
    }

    /// The norms filed under a number, best first: the number as written, then the one with
    /// text, then the norm itself ahead of its errata, then SPIJ's current set ahead of its
    /// historical one (it files many norms in both, so the first is `historico` only when the
    /// norm is in no other), then the earliest publication.
    fn catalog_norms(&self, kinds: &[&str], number: &str) -> Result<Vec<CatalogNorm>> {
        // Found by the number as written, or by its place in its numbering: "055-1999-EF" is
        // listed as "055-99-EF", and "019-90-ICTI" as "019-90-ICTI-IND".
        let key = number_key(number);
        let mut seq = None;
        let mut series: Vec<String> = Vec::new();
        for kind in kinds {
            if let Some((name, place)) = series_of(kind, number) {
                seq = Some(place);
                if !series.contains(&name) {
                    series.push(name);
                }
            }
        }
        series.resize(2, String::new());
        let mut stmt = self.conn.prepare(
            "SELECT spij_id, kind, number, title, published, issuer, fund, level, law_id
             FROM norms WHERE number_key = ?1 OR (seq = ?2 AND series IN (?3, ?4))
             ORDER BY number_key != ?1, level DESC, title LIKE 'Fe de Erratas%', fund = 'historico', published IS NULL, published, spij_id",
        )?;
        let rows = stmt.query_map(params![key, seq, series[0], series[1]], |r| {
            let spij_id: String = r.get(0)?;
            Ok(CatalogNorm {
                spij_url: format!("{SPIJ_BASE}{spij_id}"),
                spij_id,
                kind: r.get(1)?,
                number: r.get(2)?,
                title: r.get(3)?,
                published: r.get(4)?,
                issuer: r.get(5)?,
                fund: r.get(6)?,
                level: r.get(7)?,
                law_id: r.get(8)?,
            })
        })?;
        Ok(rows
            .flatten()
            .filter(|norm| kinds.contains(&norm.kind.as_str()))
            .collect())
    }

    /// How much of what SPIJ lists the index holds, and how much of what its own articles cite.
    pub fn coverage(&self) -> Result<CoverageReport> {
        let meta = |key: &str| -> Option<String> {
            self.conn
                .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
                    r.get(0)
                })
                .ok()
        };
        let catalog = meta("catalog_sha256").map(|sha256| CatalogInfo {
            fetched_at: meta("catalog_fetched_at").unwrap_or_default(),
            sha256,
            norms: meta("catalog_norms")
                .and_then(|n| n.parse().ok())
                .unwrap_or(0),
        });
        if catalog.is_none() {
            bail!("this index was built without a norm catalog");
        }

        let mut kinds: Vec<KindCoverage> = self
            .conn
            .prepare(
                "SELECT n.kind, n.fund, COALESCE(k.declared, 0), COUNT(*), SUM(n.level >= ?1)
                 FROM norms n LEFT JOIN catalog_kinds k ON k.kind = n.kind AND k.fund = n.fund
                 GROUP BY n.kind, n.fund ORDER BY n.kind, n.fund DESC",
            )?
            .query_map(params![LEVEL_TEXT], |r| {
                Ok(KindCoverage {
                    kind: r.get(0)?,
                    fund: r.get(1)?,
                    declared_by_spij: r.get::<_, i64>(2)? as usize,
                    cataloged: r.get::<_, i64>(3)? as usize,
                    with_text: r.get::<_, i64>(4)? as usize,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        kinds.sort_by_key(|kind| std::cmp::Reverse(kind.cataloged));
        let cataloged = kinds.iter().map(|k| k.cataloged).sum();
        let with_text = kinds.iter().map(|k| k.with_text).sum();

        let count = |sql: &str| -> usize {
            self.conn
                .query_row(sql, [], |r| r.get::<_, i64>(0))
                .map_or(0, |n| n as usize)
        };
        let texts = meta("texts_sha256").map(|sha256| TextsInfo {
            fetched_at: meta("texts_fetched_at").unwrap_or_default(),
            sha256,
            articles: count(
                "SELECT count(*) FROM read_articles r
                 JOIN articles a ON a.law_id = r.law_id AND a.art_num = r.art_num",
            ),
            norms: count("SELECT count(*) FROM read_norms WHERE extends = 0"),
            extended_norms: count("SELECT count(*) FROM read_norms WHERE extends = 1"),
        });

        Ok(CoverageReport {
            catalog,
            texts,
            cataloged,
            with_text,
            kinds,
            cited: self.cited_coverage()?,
        })
    }

    /// The norms the indexed articles name, and where each stands: a measure of demand that
    /// needs no usage data.
    fn cited_coverage(&self) -> Result<CitedCoverage> {
        let covered = self.catalog_kinds();
        let mut cited: HashMap<(Kinds, String), NamedBy> = HashMap::new();
        let mut stmt = self
            .conn
            .prepare("SELECT law_id, art_num, body FROM articles")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let (law_id, art_num, body): (String, String, String) =
                (row.get(0)?, row.get(1)?, row.get(2)?);
            for found in designations(&body) {
                cited
                    .entry((found.kinds, number_key(&found.number)))
                    .or_insert_with(|| (found.number.clone(), HashSet::new()))
                    .1
                    .insert((law_id.clone(), art_num.clone()));
            }
        }

        let mut report = CitedCoverage::default();
        let mut missing: BTreeMap<(std::cmp::Reverse<usize>, String, String), MissingNorm> =
            BTreeMap::new();
        for ((kinds, _), (number, articles)) in cited {
            let citing = articles.len();
            report.norms += 1;
            report.citing_articles += citing;
            let placed = self.place(kinds, &number, &covered)?;
            let found = match &placed {
                CatalogLookup::Listed(found) => found.first(),
                _ => None,
            };
            match found {
                Some(norm) if norm.level >= LEVEL_TEXT => {
                    report.with_text += 1;
                    report.citing_articles_with_text += citing;
                }
                Some(norm) => {
                    report.listed_without_text += 1;
                    report.citing_articles_listed += citing;
                    missing.insert(
                        (
                            std::cmp::Reverse(citing),
                            norm.kind.clone(),
                            norm.number.clone(),
                        ),
                        MissingNorm {
                            kind: norm.kind.clone(),
                            number: norm.number.clone(),
                            title: norm.title.clone(),
                            fund: norm.fund.clone(),
                            spij_id: Some(norm.spij_id.clone()),
                            citing_articles: citing,
                        },
                    );
                }
                None => {
                    // Counted as absent only where the catalog can tell; otherwise it is unknown.
                    if matches!(placed, CatalogLookup::NotListed { .. }) {
                        report.not_listed += 1;
                    } else {
                        report.unknown += 1;
                    }
                    report.citing_articles_unplaced += citing;
                    missing.insert(
                        (
                            std::cmp::Reverse(citing),
                            kinds[0].to_string(),
                            number.clone(),
                        ),
                        MissingNorm {
                            kind: kinds[0].to_string(),
                            number,
                            title: String::new(),
                            fund: String::new(),
                            spij_id: None,
                            citing_articles: citing,
                        },
                    );
                }
            }
        }
        report.top_missing = missing.into_values().take(25).collect();
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(name: &str) -> Option<(&'static str, String)> {
        designation(name).map(|d| (d.kinds[0], d.number))
    }

    #[test]
    fn reads_the_kind_and_number_a_name_carries() {
        assert_eq!(read("Ley N° 30933"), Some((LEY, "30933".to_string())));
        assert_eq!(
            read("Ley Nº 30933, Ley de desalojo notarial"),
            Some((LEY, "30933".to_string()))
        );
        assert_eq!(read("LEY-27444"), Some((LEY, "27444".to_string())));
        assert_eq!(
            read("Decreto Ley N.° 25475"),
            Some((DECRETO_LEY, "25475".to_string()))
        );
        assert_eq!(
            read("Decreto Legislativo 1341"),
            Some((DECRETO_LEGISLATIVO, "1341".to_string()))
        );
        assert_eq!(
            read("D. Leg. N° 1341"),
            Some((DECRETO_LEGISLATIVO, "1341".to_string()))
        );
        assert_eq!(
            read("DL-957"),
            Some((DECRETO_LEGISLATIVO, "957".to_string()))
        );
        assert_eq!(
            read("D.S. N° 004-2019-JUS"),
            Some((DECRETO_SUPREMO, "004-2019-JUS".to_string()))
        );
        assert_eq!(
            read("Decreto de Urgencia 014-2019"),
            Some((DECRETO_URGENCIA, "014-2019".to_string()))
        );
        assert_eq!(
            read("Código Procesal Constitucional de 2004, Ley 28237"),
            Some((LEY, "28237".to_string()))
        );
    }

    #[test]
    fn a_norm_that_only_mentions_another_is_not_that_other() {
        assert_eq!(read("Reglamento de la Ley N° 29733"), None);
        assert_eq!(read("TUO de la Ley 27444"), None);
        // Only the kind and number a name starts with are read as its own.
        assert_eq!(read("TUO de la Ley 27444, D.S. 004-2019-JUS"), None);
        assert_eq!(read("Decreto Supremo que reglamenta la Ley 29783"), None);
        assert_eq!(read("Ley que modifica la Ley 29733"), None);
        assert_eq!(
            read("Reglamento de la Ley de Seguridad y Salud en el Trabajo, Ley 29783"),
            None
        );
        assert_eq!(read("Ley que modifica la Ley 29733, Ley 31814"), None);
        assert_eq!(
            read("Ley de Contrataciones del Estado (Ley 30225)"),
            Some((LEY, "30225".to_string()))
        );
        assert_eq!(
            read("la Ley N° 29733, Ley de Protección de Datos Personales"),
            Some((LEY, "29733".to_string()))
        );
        assert_eq!(read("Ley Orgánica del Poder Judicial"), None);
        assert_eq!(read("Código Civil"), None);
    }

    #[test]
    fn reads_every_norm_an_article_names_once() {
        let body = "Conforme al Decreto Ley N° 25475, a la Ley N° 27444, modificada por el Decreto \
                    Legislativo N° 1272, y al Decreto Supremo N° 004-2019-JUS.";
        let found: Vec<(&str, String)> = designations(body)
            .into_iter()
            .map(|d| (d.kinds[0], d.number))
            .collect();
        assert_eq!(
            found,
            vec![
                (DECRETO_LEY, "25475".to_string()),
                (LEY, "27444".to_string()),
                (DECRETO_LEGISLATIVO, "1272".to_string()),
                (DECRETO_SUPREMO, "004-2019-JUS".to_string()),
            ]
        );
    }

    #[test]
    fn places_a_number_in_its_numbering() {
        let placed =
            |kind, number| series_of(kind, number).map(|(series, seq)| format!("{series} #{seq}"));
        // Leyes share one numbering with decretos ley and resoluciones legislativas.
        assert_eq!(placed(LEY, "30933").as_deref(), Some("LEY #30933"));
        assert_eq!(
            placed(DECRETO_LEY, "25475 (**)").as_deref(),
            Some("LEY #25475")
        );
        assert_eq!(
            placed(DECRETO_LEGISLATIVO, "1341").as_deref(),
            Some("DECRETO LEGISLATIVO #1341")
        );
        // Decretos supremos start again every year in every sector, however the year is written.
        assert_eq!(
            placed(DECRETO_SUPREMO, "055-99-EF").as_deref(),
            Some("DECRETO SUPREMO|1999|EF #55")
        );
        assert_eq!(
            placed(DECRETO_SUPREMO, "055-1999-ef").as_deref(),
            Some("DECRETO SUPREMO|1999|EF #55")
        );
        assert_eq!(
            placed(DECRETO_SUPREMO, "019-90-ICTI-IND").as_deref(),
            Some("DECRETO SUPREMO|1990|ICTI #19")
        );
        assert_eq!(
            placed(DECRETO_SUPREMO, "004-2001-JUS").as_deref(),
            Some("DECRETO SUPREMO|2001|JUS #4")
        );
        assert_eq!(
            placed(DECRETO_URGENCIA, "026-2020").as_deref(),
            Some("DECRETO DE URGENCIA|2020 #26")
        );
        // A number written in a form that carries no order belongs to no numbering.
        assert_eq!(placed(DECRETO_SUPREMO, "041-DE-SG"), None);
        assert_eq!(placed(RESOLUCION_LEGISLATIVA, "002-2011-2012-CR"), None);
        assert_eq!(placed("ORDENANZA REGIONAL", "12"), None);
    }

    #[test]
    fn numbers_are_looked_up_in_one_form() {
        assert_eq!(number_key("004-2019-JUS"), "4-2019-JUS");
        assert_eq!(number_key("4-2019-jus"), "4-2019-JUS");
        assert_eq!(number_key("30933"), "30933");
        assert_eq!(number_key("25475 (**)"), "25475");
        assert_eq!(number_key("0008-78-AA"), "8-78-AA");
    }
}
