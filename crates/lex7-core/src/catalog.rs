//! The catalog of norms SPIJ lists, whether or not the index holds their text.
//!
//! The catalog answers one question the article index cannot: does this norm exist? It is built
//! by `scripts/spij-catalog.py`, which writes one line per norm and a manifest with the number of
//! norms SPIJ declares for each kind. A kind is only trusted to say "no such norm" when the
//! catalog holds every kind that shares its numbering.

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
    CatalogInfo, CatalogNorm, CitedCoverage, CoverageReport, KindCoverage, MissingNorm,
};
use crate::store::{LexStore, SPIJ_BASE, normalize_text};

/// Text indexed and checked by leyes-pe.
pub const LEVEL_VERIFIED: u8 = 3;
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

/// The kinds a number may be filed under.
type Kinds = &'static [&'static str];
/// A number as an article wrote it, and the (law, article) pairs that name it.
type NamedBy = (String, HashSet<(String, String)>);

/// What the catalog says about a norm named in a text.
#[derive(Debug, Clone, PartialEq)]
pub enum CatalogLookup {
    /// SPIJ lists it; the best match comes first.
    Listed(Vec<CatalogNorm>),
    /// The catalog holds every kind this number could belong to, and none has it.
    NotListed { kind: String, number: String },
    /// The name carries no kind and number, or the catalog cannot answer for that kind.
    Unknown,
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

/// The norm a name designates. "Reglamento de la Ley 29733" and "TUO de la Ley 27444" name
/// another norm than the law they mention, so that mention is skipped.
fn designation(name: &str) -> Option<Designation> {
    static DERIVED: OnceLock<Regex> = OnceLock::new();
    let derived = DERIVED.get_or_init(|| {
        Regex::new(r"(?:reglamento|tuo|texto unico ordenado)(?: de la| del| de)?\s*$")
            .expect("valid pattern")
    });
    designations(name)
        .into_iter()
        .find(|d| !derived.is_match(&normalize_text(&name[..d.start])))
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
        "INSERT INTO norms (spij_id, kind, number, number_key, title, published, issuer, fund, level, law_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL)",
    )?;
    let mut loaded = 0i64;
    for line in BufReader::new(rows).lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let row: Value = serde_json::from_str(&line)?;
        let text = |key: &str| row[key].as_str().unwrap_or("").to_string();
        let number = text("number");
        insert.execute(params![
            text("spij_id"),
            text("kind"),
            number,
            number_key(&number),
            text("title"),
            row["published"].as_str(),
            text("issuer"),
            text("fund"),
            LEVEL_LISTED,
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
    let unlisted: Vec<(String, String, String, String)> = tx
        .prepare(
            "SELECT id, spij_id, title, status FROM laws
             WHERE spij_id != '' AND spij_id NOT IN (SELECT spij_id FROM norms)",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut insert_law = tx.prepare(
        "INSERT INTO norms (spij_id, kind, number, number_key, title, published, issuer, fund, level, law_id)
         VALUES (?1, ?2, ?3, ?4, ?5, NULL, '', ?6, ?7, ?8)",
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
        insert_law.execute(params![
            spij_id,
            kind,
            number,
            number_key(number),
            title,
            fund,
            LEVEL_VERIFIED,
            id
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
    /// The kinds the catalog walked in full. Empty for an index built without a catalog.
    fn catalog_kinds(&self) -> HashSet<String> {
        let Ok(mut stmt) = self.conn.prepare("SELECT DISTINCT kind FROM catalog_kinds") else {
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
        let key = number_key(&designation.number);
        let found = self
            .catalog_norms(designation.kinds, &key)
            .unwrap_or_default();
        if !found.is_empty() {
            return CatalogLookup::Listed(found);
        }
        if designation.kinds.iter().all(|kind| covered.contains(*kind)) {
            return CatalogLookup::NotListed {
                kind: designation.kinds[0].to_string(),
                number: designation.number,
            };
        }
        CatalogLookup::Unknown
    }

    /// The norms filed under a number, best first: the one with text, then the norm itself
    /// ahead of its errata, then the earliest publication.
    fn catalog_norms(&self, kinds: &[&str], key: &str) -> Result<Vec<CatalogNorm>> {
        let mut stmt = self.conn.prepare(
            "SELECT spij_id, kind, number, title, published, issuer, fund, level, law_id
             FROM norms WHERE number_key = ?1
             ORDER BY level DESC, title LIKE 'Fe de Erratas%', published IS NULL, published, spij_id",
        )?;
        let rows = stmt.query_map(params![key], |r| {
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
            .query_map(params![LEVEL_VERIFIED], |r| {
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

        Ok(CoverageReport {
            catalog,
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
        for ((kinds, key), (number, articles)) in cited {
            let citing = articles.len();
            report.norms += 1;
            report.citing_articles += citing;
            let found = self.catalog_norms(kinds, &key)?;
            match found.first() {
                Some(norm) if norm.level >= LEVEL_VERIFIED => {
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
                    if kinds.iter().all(|kind| covered.contains(*kind)) {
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
        assert_eq!(
            read("TUO de la Ley 27444, D.S. 004-2019-JUS"),
            Some((DECRETO_SUPREMO, "004-2019-JUS".to_string()))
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
    fn numbers_are_looked_up_in_one_form() {
        assert_eq!(number_key("004-2019-JUS"), "4-2019-JUS");
        assert_eq!(number_key("4-2019-jus"), "4-2019-JUS");
        assert_eq!(number_key("30933"), "30933");
        assert_eq!(number_key("25475 (**)"), "25475");
        assert_eq!(number_key("0008-78-AA"), "8-78-AA");
    }
}
