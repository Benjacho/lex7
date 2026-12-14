use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::OnceLock;

use anyhow::{Context, Result, anyhow};
use regex::Regex;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::catalog::CatalogLookup;
use crate::model::{
    ArticleFinding, CatalogNorm, ArticleStatus, CitationIssue, CongressBillRecord, CongressFindingRecord,
    CongressQueryResult, LeanTheoremRef, NormSummary, RefCheckResult, SearchHit, SnapshotMeta,
    CitedArticle, UncheckedMention, VerifiedCitation, VerifyReport,
};

pub(crate) const SPIJ_BASE: &str = "https://spij.minjus.gob.pe/spij-ext-web/#/detallenorma/";
const LEYES_PE_BLOB_BASE: &str = "https://github.com/crafter-research/leyes-pe/blob/v0.3.0/";

/// How an explicit citation opens: the article designation and whatever sits between it and the norm.
const CITE_PREFIX: &str = r"(?i)\b(?:(?:art[ií]culos?|arts?\.?)\s+(?P<art>(?:TP-[IVXL]+\b|[IVXL]{1,6}\s+del\s+(?:T[ií]tulo\s+Preliminar\b|T\.\s?P\.|TP\b)|\d+(?:\s*-\s*[A-Z]{1,2})?\b))|norma\s+(?P<norma>[IVXL]{1,6}\s+del\s+(?:T[ií]tulo\s+Preliminar\b|T\.\s?P\.|TP\b)))(?P<mid>[^.;\n]{0,45}?)\b(?:del?\s+la\s+|del\s+|de\s+)";

/// Norm designations recognised after an article, spelled the way they are written out.
const LAW_NAMES: &str = r"(?:Reglamento\s+(?:de\s+la\s+|del\s+)?(?:Ley\s+(?:Org[aá]nica\s+)?(?:N\.?\s*[°º]?\s*)?\d{4,5}|Ley\s+de\s+Protecci[oó]n\s+de\s+Datos\s+Personales|Ley\s+General\s+de\s+Contrataciones\s+P[uú]blicas|Ley\s+de\s+IA(?:\s+N\.?\s*[°º]?\s*\d{4,5})?)|D\.?\s*S\.?\s*(?:N\.?\s*[°º]?\s*)?\d{2,3}-\d{2,4}-[A-Z]{2,5}|D\.?\s*Leg\.?\s*(?:N\.?\s*[°º]?\s*)?\d{2,5}|D\.?\s*L\.?\s*(?:N\.?\s*[°º]?\s*)?\d{2,5}|Ley\s+(?:Org[aá]nica\s+)?(?:N\.?\s*[°º]?\s*)?\d{4,5}|R\.?\s*M\.?\s*(?:N\.?\s*[°º]?\s*)?\d{2,4}-\d{2,4}-[A-Z]{2,5}|TUO\s+(?:de\s+la\s+|del\s+)?(?:LPAG|Ley\s+del\s+IGV|IGV|C[oó]digo\s+Procesal\s+Civil|C[oó]digo\s+Tributario|Ley\s+(?:N\.?\s*[°º]?\s*)?\d{4,5})|Ley\s+del\s+IGV|Constituci[oó]n(?:\s+Pol[ií]tica(?:\s+del\s+Per[uú])?(?:\s+de\s+(?:1993|1979))?)?|C[oó]digo\s+(?:Civil|Penal|Procesal\s+Civil|Procesal\s+Penal|Procesal\s+Constitucional|Tributario|de\s+Ejecuci[oó]n\s+Penal)|LPAG|CPC)";

/// Abbreviations courts use for the codes in the index, mapped to the norm each one names.
const LAW_ABBREVIATIONS: &[(&str, &str)] = &[
    ("NCPConst", "LEY-31307"),
    ("CPConst", "LEY-31307"),
    ("NCPP", "DL-957"),
    ("CPP", "DL-957"),
    ("CPC", "RM-010-93-JUS"),
    ("CEP", "DL-654"),
    ("LGS", "LEY-26887"),
    ("LOM", "LEY-27972"),
    ("LOPE", "LEY-29158"),
    ("CP", "DL-635"),
    ("CC", "DL-295"),
    ("CT", "DS-133-2013-EF"),
    ("Const.", "CON-1993"),
];

/// One article designation: a Título Preliminar numeral, or a number with an optional letter
/// suffix and numerals ("431.1", "45-A", "2.24").
const ART_NUM: &str = r"(?:TP-[IVXL]+\b|[IVXL]{1,6}\s+del\s+(?:T[ií]tulo\s+Preliminar\b|T\.\s?P\.|TP\b)|\d{1,4}(?:-[A-Z]{1,2})?\b[°º]?(?:\.\d{1,2}\b){0,2}|(?-i:[IVXL]{1,6})\b)";

/// Words that mean the norm after them is not the one the article belongs to.
const BRIDGE_GUARDS: &[&str] = &[
    "derogad",
    "modificad",
    "sustituid",
    "incorporad",
    "reemplazad",
    "por la",
    "por el",
    "mediante",
    "remite",
    "reglamento",
];

pub struct LexStore {
    pub(crate) conn: Connection,
}

/// Why a norm the article index does not hold cannot be checked, with what the catalog knows.
struct PlacedNorm {
    /// The name is a decree's kind and number: only the catalog says which norm it is.
    decree: bool,
    reason: &'static str,
    norm: Option<CatalogNorm>,
    last_number: Option<i64>,
    as_of: Option<String>,
}

impl LexStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path.as_ref())
            .with_context(|| format!("failed to open sqlite db {}", path.as_ref().display()))?;
        conn.pragma_update(None, "query_only", true).ok();
        Ok(Self { conn })
    }

    /// Build a fresh SQLite + FTS5 database from a pinned `leyes-pe` snapshot directory
    /// (and optional `leyes-pe-articulos.jsonl` for full verbatim SPIJ article text).
    pub fn ingest(
        snapshot_dir: impl AsRef<Path>,
        articles_jsonl: Option<&Path>,
        out_db: impl AsRef<Path>,
    ) -> Result<SnapshotMeta> {
        Self::ingest_with_catalog(snapshot_dir, articles_jsonl, None, out_db)
    }

    /// `ingest`, plus the catalog of norms SPIJ lists (the directory `scripts/spij-catalog.py`
    /// writes), so the index can tell a norm it has no text for from one that does not exist.
    pub fn ingest_with_catalog(
        snapshot_dir: impl AsRef<Path>,
        articles_jsonl: Option<&Path>,
        catalog_dir: Option<&Path>,
        out_db: impl AsRef<Path>,
    ) -> Result<SnapshotMeta> {
        Self::ingest_with_texts(snapshot_dir, articles_jsonl, catalog_dir, None, out_db)
    }

    /// `ingest_with_catalog`, plus the text read from SPIJ for norms leyes-pe does not hold (the
    /// directory `scripts/spij-texts.py` writes).
    pub fn ingest_with_texts(
        snapshot_dir: impl AsRef<Path>,
        articles_jsonl: Option<&Path>,
        catalog_dir: Option<&Path>,
        texts_dir: Option<&Path>,
        out_db: impl AsRef<Path>,
    ) -> Result<SnapshotMeta> {
        let snapshot_dir = snapshot_dir.as_ref();
        let out_db = out_db.as_ref();
        if let Some(parent) = out_db.parent() {
            fs::create_dir_all(parent)?;
        }
        if out_db.exists() {
            fs::remove_file(out_db)?;
        }

        let mut conn = Connection::open(out_db)?;
        conn.execute_batch(SCHEMA_SQL)?;

        let lint_raw = fs::read_to_string(snapshot_dir.join("lint-index.json"))
            .context("missing lint-index.json in snapshot_dir")?;
        let mut lint: Value = serde_json::from_str(&lint_raw)?;

        let congreso_raw = fs::read_to_string(snapshot_dir.join("congreso.json"))
            .context("missing congreso.json in snapshot_dir")?;
        let congreso: Value = serde_json::from_str(&congreso_raw)?;

        // Optional verbatim article texts keyed by (law_id, art_num)
        let mut verbatim_map: HashMap<(String, String), (String, String)> = HashMap::new();
        if let Some(jsonl_path) = articles_jsonl {
            let f = File::open(jsonl_path)
                .with_context(|| format!("failed to open {}", jsonl_path.display()))?;
            for line in BufReader::new(f).lines() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                let row: Value = serde_json::from_str(&line)?;
                let law_id = row["law_id"].as_str().unwrap_or("").to_string();
                let art = normalize_art_key(row["art"].as_str().unwrap_or(""));
                let heading = row["heading"].as_str().unwrap_or("").to_string();
                let text = row["text"].as_str().unwrap_or("").to_string();
                if !law_id.is_empty() && !art.is_empty() {
                    verbatim_map.insert((law_id, art), (heading, text));
                }
            }
        }

        let texts = match texts_dir {
            Some(dir) => Some(crate::texts::apply(dir, &mut lint, &mut verbatim_map)?),
            None => None,
        };

        let tx = conn.transaction()?;

        let snapshot_date = lint["snapshot"]
            .as_str()
            .or_else(|| lint["generated_at"].as_str())
            .unwrap_or("unknown")
            .to_string();
        let source = lint["source"]
            .as_str()
            .unwrap_or("MINJUSDH SPIJ via leyes-pe")
            .to_string();

        let mut laws_count = 0usize;
        let mut articles_count = 0usize;
        let mut verbatim_articles_count = 0usize;

        if let Some(laws) = lint["laws"].as_array() {
            let mut stmt_law = tx.prepare(
                "INSERT INTO laws (id, title, short_name, spij_id, spij_url, status, replaced_by, max_num, max_int, tp_max, index_complete, aliases_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            )?;
            let mut stmt_art = tx.prepare(
                "INSERT OR REPLACE INTO articles (law_id, art_num, status, heading, body)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            let mut stmt_fts = tx.prepare(
                "INSERT INTO articles_fts (law_id, art_num, status, title, heading, body)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;

            for law in laws {
                let id = law["id"].as_str().unwrap_or("").to_string();
                if id.is_empty() {
                    continue;
                }
                let title = law["title"].as_str().unwrap_or(&id).to_string();
                let short_name = law["short"].as_str().unwrap_or(&title).to_string();
                let spij_id = law["spij_id"].as_str().unwrap_or("").to_string();
                let spij_url = if spij_id.is_empty() {
                    String::new()
                } else {
                    format!("{SPIJ_BASE}{spij_id}")
                };
                let status_raw = law["status"].as_str().unwrap_or("in_force");
                let status = if status_raw.to_lowercase().contains("repeal")
                    || status_raw.to_lowercase().contains("derog")
                {
                    "repealed"
                } else {
                    "in_force"
                };
                let replaced_by = law["replaced_by"].as_str().map(|s| s.to_string());
                let aliases: Vec<String> = law["aliases"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();

                let live_arts: Vec<String> = law["articles"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(normalize_art_key))
                            .collect()
                    })
                    .unwrap_or_default();
                let repealed_arts: Vec<String> = law["repealed"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(normalize_art_key))
                            .collect()
                    })
                    .unwrap_or_default();

                let mut all_arts: HashSet<String> = HashSet::new();
                for a in &live_arts {
                    all_arts.insert(a.clone());
                }
                for a in &repealed_arts {
                    all_arts.insert(a.clone());
                }

                // Exact leyes-pe completeness check
                let mut max_int: i64 = 0;
                let mut suf_max: i64 = 0;
                let mut tp_max = String::new();
                for a in &all_arts {
                    if a.chars().all(|c| c.is_ascii_digit()) {
                        if let Ok(n) = a.parse::<i64>() {
                            max_int = max_int.max(n);
                        }
                    } else if let Some(rest) = a.strip_prefix("TP-") {
                        if !rest.is_empty() && rest.chars().all(|c| "IVXL".contains(c)) {
                            if tp_max.is_empty() || roman_val(rest) > roman_val(&tp_max) {
                                tp_max = rest.to_string();
                            }
                        }
                    } else if let Some((head, _)) = a.split_once('-') {
                        if head.chars().all(|c| c.is_ascii_digit()) {
                            if let Ok(n) = head.parse::<i64>() {
                                suf_max = suf_max.max(n);
                            }
                        }
                    }
                }
                let ints = (1..=max_int)
                    .filter(|n| all_arts.contains(&n.to_string()))
                    .count() as i64;
                let raw_max_num = law["max_num"].as_i64().unwrap_or(0);
                let max_num = if raw_max_num > 0 { raw_max_num } else { max_int };
                let index_complete =
                    max_int > 0 && ints == max_int && suf_max <= max_int && max_num == max_int;

                stmt_law.execute(params![
                    id,
                    title,
                    short_name,
                    spij_id,
                    spij_url,
                    status,
                    replaced_by,
                    max_num,
                    max_int,
                    tp_max,
                    if index_complete { 1i64 } else { 0i64 },
                    serde_json::to_string(&aliases)?,
                ])?;
                laws_count += 1;

                let repealed_set: HashSet<&str> =
                    repealed_arts.iter().map(|s| s.as_str()).collect();
                for art_num in all_arts {
                    let art_status = if repealed_set.contains(art_num.as_str()) {
                        "repealed"
                    } else {
                        "in_force"
                    };
                    let (heading, body) = match verbatim_map.get(&(id.clone(), art_num.clone())) {
                        Some((h, b)) => {
                            verbatim_articles_count += 1;
                            (h.clone(), b.clone())
                        }
                        None => (format!("Artículo {art_num}"), String::new()),
                    };
                    stmt_art.execute(params![id, art_num, art_status, heading, body])?;
                    stmt_fts.execute(params![id, art_num, art_status, title, heading, body])?;
                    articles_count += 1;
                }
            }
        }

        // Repealed laws rules
        if let Some(rep_laws) = lint["repealed_laws"].as_array() {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO repealed_laws (id, regex, label, replaced_by, spij_id, replaced_spij)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for rl in rep_laws {
                stmt.execute(params![
                    rl["id"].as_str().unwrap_or(""),
                    rl["regex"].as_str().unwrap_or(""),
                    rl["label"].as_str().unwrap_or(""),
                    rl["replaced_by"].as_str().unwrap_or(""),
                    rl["spij_id"].as_str().unwrap_or(""),
                    rl["replaced_spij"].as_str().unwrap_or(""),
                ])?;
            }
        }

        // Stale agency rules
        if let Some(agencies) = lint["stale_agencies"].as_array() {
            let mut stmt = tx.prepare(
                "INSERT INTO stale_agencies (regex, old_name, current_name, note, spij_id)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for ag in agencies {
                stmt.execute(params![
                    ag["regex"].as_str().unwrap_or(""),
                    ag["old"].as_str().unwrap_or(""),
                    ag["current"].as_str().unwrap_or(""),
                    ag["note"].as_str().unwrap_or(""),
                    ag["spij_id"].as_str().unwrap_or(""),
                ])?;
            }
        }

        // Congress findings & bills
        let mut congreso_findings_count = 0usize;
        if let Some(findings) = congreso["findings"].as_array() {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO congreso_findings
                 (id, pls_json, category, severity, title, law_id, law_art, law_quote, explanation, impact, issue_no, issue_state)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            )?;
            let mut stmt_fts = tx.prepare(
                "INSERT INTO congreso_fts (kind, ref_id, title, body) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for f in findings {
                let id = f["id"].as_str().unwrap_or("").to_string();
                let pls: Vec<String> = f["pls"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let cat = f["cat"].as_str().unwrap_or("").to_string();
                let sev = f["sev"].as_str().unwrap_or("").to_string();
                let title = f["title"].as_str().unwrap_or("").to_string();
                let law_id = f["law"]["id"].as_str().map(|s| s.to_string());
                let law_art = f["law"]["art"].as_str().map(|s| s.to_string());
                let law_quote = f["lawQuote"].as_str().map(|s| s.to_string());
                let explanation = f["explanation"].as_str().unwrap_or("").to_string();
                let impact = f["impact"].as_str().unwrap_or("").to_string();
                let issue_no = f["issue"]["no"].as_i64();
                let issue_state = f["issue"]["state"].as_str().map(|s| s.to_string());

                stmt.execute(params![
                    id,
                    serde_json::to_string(&pls)?,
                    cat,
                    sev,
                    title,
                    law_id,
                    law_art,
                    law_quote,
                    explanation,
                    impact,
                    issue_no,
                    issue_state,
                ])?;
                let body = format!("{} {} {}", pls.join(" "), explanation, impact);
                stmt_fts.execute(params!["finding", id, title, body])?;
                congreso_findings_count += 1;
            }
        }

        if let Some(bills) = congreso["bills"].as_array() {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO congreso_bills
                 (id, camara, estado, grupo, autor, stage, fecha, portal, pdf, titulo, findings_count)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            )?;
            let mut stmt_fts = tx.prepare(
                "INSERT INTO congreso_fts (kind, ref_id, title, body) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for b in bills {
                let id = b["id"].as_str().unwrap_or("").to_string();
                let titulo = b["titulo"].as_str().unwrap_or("").to_string();
                let autor = b["autor"].as_str().unwrap_or("").to_string();
                let grupo = b["grupo"].as_str().unwrap_or("").to_string();
                let fcount = b["findings"]
                    .as_array()
                    .map(|a| a.len() as i64)
                    .unwrap_or(0);
                stmt.execute(params![
                    id,
                    b["camara"].as_str().unwrap_or(""),
                    b["estado"].as_str().unwrap_or(""),
                    grupo,
                    autor,
                    b["stage"].as_str().unwrap_or(""),
                    b["fecha"].as_str().unwrap_or(""),
                    b["portal"].as_str().unwrap_or(""),
                    b["pdf"].as_str().unwrap_or(""),
                    titulo,
                    fcount,
                ])?;
                let body = format!("{id} {autor} {grupo}");
                stmt_fts.execute(params!["bill", id, titulo, body])?;
            }
        }

        // Load Lean 4 theorem source locations & article-level findings (automated + deep_read + hierarchy)
        ingest_article_findings(&tx, snapshot_dir)?;

        if let Some(texts) = &texts {
            crate::texts::record(&tx, texts)?;
        }
        if let Some(dir) = catalog_dir {
            crate::catalog::ingest_catalog(&tx, dir)?;
        }

        // Save meta
        let mut stmt_meta =
            tx.prepare("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)")?;
        stmt_meta.execute(params!["snapshot_date", snapshot_date])?;
        stmt_meta.execute(params!["source", source])?;
        stmt_meta.execute(params!["laws_count", laws_count.to_string()])?;
        stmt_meta.execute(params!["articles_count", articles_count.to_string()])?;
        stmt_meta.execute(params![
            "verbatim_articles_count",
            verbatim_articles_count.to_string()
        ])?;
        stmt_meta.execute(params![
            "congreso_findings_count",
            congreso_findings_count.to_string()
        ])?;

        drop(stmt_meta);
        tx.commit()?;

        Ok(SnapshotMeta {
            snapshot_date,
            source,
            laws_count,
            articles_count,
            verbatim_articles_count,
            congreso_findings_count,
        })
    }

    pub fn meta(&self) -> Result<SnapshotMeta> {
        let get = |k: &str| -> String {
            self.conn
                .query_row("SELECT value FROM meta WHERE key = ?1", params![k], |r| {
                    r.get::<_, String>(0)
                })
                .unwrap_or_default()
        };
        Ok(SnapshotMeta {
            snapshot_date: get("snapshot_date"),
            source: get("source"),
            laws_count: get("laws_count").parse().unwrap_or(0),
            articles_count: get("articles_count").parse().unwrap_or(0),
            verbatim_articles_count: get("verbatim_articles_count").parse().unwrap_or(0),
            congreso_findings_count: get("congreso_findings_count").parse().unwrap_or(0),
        })
    }

    pub fn all_norms(&self) -> Result<Vec<NormSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, short_name, spij_id, spij_url, status, replaced_by, max_num, index_complete, aliases_json
             FROM laws ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            let aliases_json: String = r.get(9)?;
            let aliases: Vec<String> = serde_json::from_str(&aliases_json).unwrap_or_default();
            Ok(NormSummary {
                id: r.get(0)?,
                title: r.get(1)?,
                short_name: r.get(2)?,
                spij_id: r.get(3)?,
                spij_url: r.get(4)?,
                status: r.get(5)?,
                replaced_by: r.get(6)?,
                max_num: r.get(7)?,
                index_complete: r.get::<_, i64>(8)? != 0,
                aliases,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Resolve a fuzzy Peruvian norm query (e.g. "LPAG", "Ley 32069", "D.S. 055-99-EF",
    /// "TUO del IGV", "Constitución") into ranked canonical `NormSummary` matches.
    pub fn resolve_norm(&self, query: &str, limit: usize) -> Result<Vec<NormSummary>> {
        Ok(self.scored_norms(query)?.into_iter().take(limit).map(|(_, n)| n).collect())
    }

    /// The norm a name certainly refers to: its id, an alias, its title, or a name whose every
    /// word is in it. A partial resemblance ("Ley Orgánica del Poder Judicial" against "Ley
    /// Orgánica del Poder Ejecutivo") is no match.
    fn confident_norm(&self, query: &str) -> Result<Option<NormSummary>> {
        Ok(self
            .scored_norms(query)?
            .into_iter()
            .next()
            .filter(|(score, _)| *score >= 600)
            .map(|(_, norm)| norm))
    }

    fn scored_norms(&self, query: &str) -> Result<Vec<(i32, NormSummary)>> {
        let q_norm = normalize_text(query);
        let q_compact = compact_norm_id(query);
        if q_norm.is_empty() {
            return Ok(Vec::new());
        }

        let q_nums: Vec<String> = q_norm
            .split_whitespace()
            .filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()))
            .map(strip_leading_zeros)
            .collect();

        let norms = self.all_norms()?;
        let mut scored: Vec<(i32, NormSummary)> = Vec::new();

        for n in norms {
            let mut score = 0i32;
            let id_compact = compact_norm_id(&n.id);
            let title_norm = normalize_text(&n.title);
            let short_norm = normalize_text(&n.short_name);
            let haystack = format!(
                "{} {} {} {}",
                normalize_text(&n.id),
                title_norm,
                short_norm,
                n.aliases
                    .iter()
                    .map(|a| normalize_text(a))
                    .collect::<Vec<_>>()
                    .join(" ")
            );

            // If the query names explicit norm number(s) (e.g. "Ley 28677", "D.S. 016-2024-JUS",
            // "Constitución de 1979"), require every numeric identifier to match the candidate so
            // out-of-index laws never fuzzy-match an unrelated statute.
            if !q_nums.is_empty() {
                let cand_nums: HashSet<String> = haystack
                    .split_whitespace()
                    .filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()))
                    .map(strip_leading_zeros)
                    .collect();
                let all_nums_match = q_nums.iter().all(|qn| {
                    cand_nums.contains(qn)
                        || (qn.len() == 4
                            && qn.starts_with("19")
                            && cand_nums.contains(&strip_leading_zeros(&qn[2..])))
                });
                if !all_nums_match {
                    continue;
                }
            }

            if id_compact == q_compact {
                score = 1000;
            } else if n
                .aliases
                .iter()
                .any(|a| normalize_text(a) == q_norm || compact_norm_id(a) == q_compact)
            {
                score = 900;
            } else if short_norm == q_norm || title_norm == q_norm {
                score = 850;
            } else if !q_compact.is_empty() && id_compact.contains(&q_compact) {
                score = 700;
            } else {
                // Token overlap score across title, short_name, aliases, and id
                let tokens: Vec<&str> = q_norm
                    .split_whitespace()
                    .filter(|t| t.len() >= 2 && !is_stopword(t))
                    .collect();
                if !tokens.is_empty() {
                    let matched = tokens.iter().filter(|t| haystack.contains(**t)).count();
                    if matched == tokens.len() {
                        score = 600 + (matched as i32 * 20);
                    } else if matched > 0 {
                        score = (matched as i32 * 100) / (tokens.len() as i32);
                    }
                }
            }

            // Slight preference for in_force over repealed when scores tie
            if score > 0 {
                if n.status == "in_force" {
                    score += 5;
                }
                scored.push((score, n));
            }
        }

        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
        Ok(scored)
    }

    /// Verify an article reference against the SPIJ snapshot (4-state: in_force, repealed,
    /// missing, unverifiable) and return verbatim text when present.
    pub fn get_article(&self, law_query: &str, art_query: &str) -> Result<RefCheckResult> {
        let mut result = self.article_in_index(law_query, art_query)?;
        if let Some(spij_id) = self.read_from(&result.law_id, &result.article) {
            result.spij_url = Self::spij_url_of(&spij_id);
            result.spij_id = spij_id;
            result.text_level = Some(crate::texts::TEXT_LEVEL_READ.to_string());
        }
        Ok(result)
    }

    fn article_in_index(&self, law_query: &str, art_query: &str) -> Result<RefCheckResult> {
        let matches = self.resolve_norm(law_query, 1)?;
        let law = matches
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("unknown norm: '{law_query}'"))?;

        let art_key = normalize_art_key(art_query);
        if art_key.is_empty() {
            return Err(anyhow!("invalid article designation: '{art_query}'"));
        }

        let row: Option<(String, String, String)> = self
            .conn
            .query_row(
                "SELECT status, heading, body FROM articles WHERE law_id = ?1 AND art_num = ?2",
                params![law.id, art_key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        let findings = self.article_findings(&law.id, &art_key)?;

        if law.status == "repealed" {
            let repl = law
                .replaced_by
                .as_deref()
                .map(|r| format!(" Reemplazada por: {r}."))
                .unwrap_or_default();
            return Ok(RefCheckResult {
                status: ArticleStatus::Repealed,
                reason: "law_repealed".to_string(),
                law_id: law.id,
                law_title: law.title.clone(),
                law_status: law.status,
                replaced_by: law.replaced_by,
                article: art_key,
                spij_id: law.spij_id,
                spij_url: law.spij_url,
                max_num: law.max_num,
                index_complete: law.index_complete,
                heading: row.as_ref().map(|r| r.1.clone()),
                text: row
                    .as_ref()
                    .filter(|r| !r.2.is_empty())
                    .map(|r| r.2.clone()),
                findings,
                text_level: None,
                explanation: format!("La norma {} figura como derogada en el SPIJ.{repl}", law.title),
            });
        }

        if let Some((art_status, heading, body)) = row {
            let text_opt = if body.is_empty() { None } else { Some(body) };
            if art_status == "repealed" {
                return Ok(RefCheckResult {
                    status: ArticleStatus::Repealed,
                    reason: "article_repealed".to_string(),
                    law_id: law.id,
                    law_title: law.title.clone(),
                    law_status: law.status,
                    replaced_by: law.replaced_by,
                    article: art_key.clone(),
                    spij_id: law.spij_id,
                    spij_url: law.spij_url,
                    max_num: law.max_num,
                    index_complete: law.index_complete,
                    heading: Some(heading),
                    text: text_opt,
                    findings,
                    text_level: None,
                    explanation: format!(
                        "El art. {art_key} de {} figura como DEROGADO en el texto consolidado del SPIJ.",
                        law.title
                    ),
                });
            }
            return Ok(RefCheckResult {
                status: ArticleStatus::InForce,
                reason: "in_index".to_string(),
                law_id: law.id,
                law_title: law.title.clone(),
                law_status: law.status,
                replaced_by: law.replaced_by,
                article: art_key.clone(),
                spij_id: law.spij_id,
                spij_url: law.spij_url,
                max_num: law.max_num,
                index_complete: law.index_complete,
                heading: Some(heading),
                text: text_opt,
                findings,
                text_level: None,
                explanation: format!(
                    "El art. {art_key} de {} existe y está VIGENTE en el texto consolidado del SPIJ.",
                    law.title
                ),
            });
        }

        // Título Preliminar numerals run I..tp_max with no gaps: one past tp_max does not exist.
        if let Some(roman) = art_key.strip_prefix("TP-") {
            let tp_max: String = self
                .conn
                .query_row("SELECT tp_max FROM laws WHERE id = ?1", params![law.id], |r| r.get(0))
                .optional()?
                .unwrap_or_default();
            if !tp_max.is_empty() && roman_val(roman) > roman_val(&tp_max) {
                return Ok(RefCheckResult {
                    status: ArticleStatus::Missing,
                    reason: "beyond_preliminary_title".to_string(),
                    law_id: law.id,
                    law_title: law.title.clone(),
                    law_status: law.status,
                    replaced_by: law.replaced_by,
                    article: art_key.clone(),
                    spij_id: law.spij_id,
                    spij_url: law.spij_url,
                    max_num: law.max_num,
                    index_complete: law.index_complete,
                    heading: None,
                    text: None,
                    findings,
                    text_level: None,
                    explanation: format!(
                        "El art. {roman} del Título Preliminar NO existe en {} (su Título Preliminar llega hasta el art. {tp_max}).",
                        law.title
                    ),
                });
            }
        }

        // Not in index: distinguish missing (provable on complete index) vs unverifiable (partial index or suffix)
        if !law.index_complete {
            return Ok(RefCheckResult {
                status: ArticleStatus::Unverifiable,
                reason: "index_partial".to_string(),
                law_id: law.id,
                law_title: law.title.clone(),
                law_status: law.status,
                replaced_by: law.replaced_by,
                article: art_key,
                spij_id: law.spij_id,
                spij_url: law.spij_url,
                max_num: law.max_num,
                index_complete: false,
                heading: None,
                text: None,
                findings,
                text_level: None,
                explanation: format!(
                    "El índice SPIJ de {} es parcial; no se puede probar inexistencia sin consultar el texto oficial.",
                    law.title
                ),
            });
        }

        if let Ok(n) = art_key.parse::<i64>() {
            let reason = if n > law.max_num {
                "beyond_last_article"
            } else {
                "absent_from_complete_index"
            };
            return Ok(RefCheckResult {
                status: ArticleStatus::Missing,
                reason: reason.to_string(),
                law_id: law.id,
                law_title: law.title.clone(),
                law_status: law.status,
                replaced_by: law.replaced_by,
                article: art_key.clone(),
                spij_id: law.spij_id,
                spij_url: law.spij_url,
                max_num: law.max_num,
                index_complete: true,
                heading: None,
                text: None,
                findings,
                text_level: None,
                explanation: format!(
                    "El art. {art_key} NO existe en {} (el texto consolidado del SPIJ termina en el art. {}).",
                    law.title, law.max_num
                ),
            });
        }

        Ok(RefCheckResult {
            status: ArticleStatus::Unverifiable,
            reason: "unregistered_suffix".to_string(),
            law_id: law.id,
            law_title: law.title.clone(),
            law_status: law.status,
            replaced_by: law.replaced_by,
            article: art_key,
            spij_id: law.spij_id,
            spij_url: law.spij_url,
            max_num: law.max_num,
            index_complete: law.index_complete,
            heading: None,
            text: None,
            findings,
            text_level: None,
            explanation: format!(
                "No registrado en el snapshot del SPIJ para {} (puede ser un sufijo nuevo o título preliminar).",
                law.title
            ),
        })
    }

    pub fn article_findings(&self, law_id: &str, art_num: &str) -> Result<Vec<ArticleFinding>> {
        let mut stmt = self.conn.prepare(
            "SELECT finding_id, origin, kind, severity, title, summary, impact, quote, theorems_json
             FROM article_findings
             WHERE law_id = ?1 AND art_num = ?2
             ORDER BY origin, finding_id",
        )?;
        let rows = stmt.query_map(params![law_id, art_num], |r| {
            let theorems_json: String = r.get(8)?;
            let theorems: Vec<LeanTheoremRef> =
                serde_json::from_str(&theorems_json).unwrap_or_default();
            Ok(ArticleFinding {
                id: r.get(0)?,
                origin: r.get(1)?,
                kind: r.get(2)?,
                severity: r.get(3)?,
                title: r.get(4)?,
                summary: r.get(5)?,
                impact: r.get(6)?,
                quote: r.get(7)?,
                theorems,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn search_articles(
        &self,
        query: &str,
        law_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SearchHit>> {
        let resolved_law_id = match law_filter {
            Some(lq) if !lq.trim().is_empty() => {
                self.resolve_norm(lq, 1)?.into_iter().next().map(|n| n.id)
            }
            _ => None,
        };

        let fts_query = build_fts_query(query);
        if fts_query.is_empty() {
            return Ok(Vec::new());
        }

        let sql = if resolved_law_id.is_some() {
            "SELECT f.law_id, l.title, f.art_num, f.status, f.heading,
                    snippet(articles_fts, 5, '[', ']', '...', 24) AS snip,
                    l.spij_url, bm25(articles_fts) AS rank
             FROM articles_fts f
             JOIN laws l ON l.id = f.law_id
             WHERE articles_fts MATCH ?1 AND f.law_id = ?2
             ORDER BY rank
             LIMIT ?3"
        } else {
            "SELECT f.law_id, l.title, f.art_num, f.status, f.heading,
                    snippet(articles_fts, 5, '[', ']', '...', 24) AS snip,
                    l.spij_url, bm25(articles_fts) AS rank
             FROM articles_fts f
             JOIN laws l ON l.id = f.law_id
             WHERE articles_fts MATCH ?1
             ORDER BY rank
             LIMIT ?2"
        };

        let mut stmt = self.conn.prepare(sql)?;
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<SearchHit> {
            let heading: String = r.get(4)?;
            let snip: String = r.get(5)?;
            Ok(SearchHit {
                law_id: r.get(0)?,
                law_title: r.get(1)?,
                art_num: r.get(2)?,
                status: r.get(3)?,
                heading: heading.clone(),
                snippet: if snip.trim().is_empty() { heading } else { snip },
                spij_url: r.get(6)?,
                rank: r.get(7)?,
            })
        };

        let hits = if let Some(lid) = resolved_law_id {
            stmt.query_map(params![fts_query, lid, limit as i64], map_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            stmt.query_map(params![fts_query, limit as i64], map_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };

        Ok(hits)
    }

    /// Deterministically verify Peruvian citations, repealed laws, and extinct public agencies
    /// inside any free-form text (legal memo, brief, or LLM response).
    ///
    /// Reads citations the way rulings write them ("art. 431.1 del CPP", "artículos 268, 269 y
    /// 270 del CPP") and lists every article mention it could not check in `unchecked`.
    pub fn verify_citations(&self, text: &str) -> Result<VerifyReport> {
        self.verify(text, true)
    }

    /// The citation reading the preregistered benchmark was graded with: explicit
    /// "artículo N de <norma>" citations only. Changing it would change published scores.
    pub fn verify_citations_prereg(&self, text: &str) -> Result<VerifyReport> {
        self.verify(text, false)
    }

    fn verify(&self, text: &str, extended: bool) -> Result<VerifyReport> {
        let meta = self.meta()?;
        let mut issues: Vec<CitationIssue> = Vec::new();
        let mut verified: Vec<VerifiedCitation> = Vec::new();
        let mut seen_refs: HashSet<(String, String)> = HashSet::new();
        // Where the explicit pass already settled a citation, so the extended pass leaves it alone.
        let mut settled_starts: HashSet<usize> = HashSet::new();
        let mut unchecked: Vec<UncheckedMention> = Vec::new();

        // 1. Detect explicit article + norm citations (e.g. "art. 210 del D.S. 006-2026-JUS",
        //    "artículo 34-A del TUO del IGV", "art. 146 del Reglamento de la Ley 29733",
        //    "artículo VI del Título Preliminar del Código Procesal Penal",
        //    "Norma IV del Título Preliminar del Código Tributario")
        let cite_re = Regex::new(&[CITE_PREFIX, "(?P<law>", LAW_NAMES, ")"].concat())?;

        for cap in cite_re.captures_iter(text) {
            let full_match = cap.get(0).map(|m| m.as_str()).unwrap_or("");
            // `norma` only ever captures a Título Preliminar numeral ("Norma IV del Título Preliminar").
            let art_raw = cap
                .name("art")
                .or_else(|| cap.name("norma"))
                .map(|m| m.as_str())
                .unwrap_or("");
            let mid_raw = cap.name("mid").map(|m| m.as_str()).unwrap_or("");
            let law_raw = cap.name("law").map(|m| m.as_str()).unwrap_or("");
            // Guard against bridging across repeal/modification clauses or skipping "Reglamento"
            let mid_norm = normalize_text(mid_raw);
            if BRIDGE_GUARDS.iter().any(|kw| mid_norm.contains(kw)) {
                continue;
            }
            // "el artículo 283 y el artículo 2 de la Constitución": the norm belongs to the
            // nearer article, so the extended pass decides whether the first one shares it.
            if extended && extended_patterns().mention.is_match(mid_raw) {
                continue;
            }
            // The benchmark grader keeps looking a norm up by name alone.
            let found = if extended {
                self.article_of_named_norm(law_raw, art_raw)
            } else {
                self.get_article(law_raw, art_raw).ok()
            };
            if let Some(res) = found {
                settled_starts.insert(cap.get(0).map(|m| m.start()).unwrap_or(0));
                let key = (res.law_id.clone(), res.article.clone());
                if !seen_refs.insert(key) {
                    continue;
                }
                verified.push(VerifiedCitation {
                    law_id: res.law_id.clone(),
                    article: res.article.clone(),
                    status: res.status.clone(),
                    quote: full_match.to_string(),
                    text_level: res.text_level.clone(),
                    spij_url: res.spij_url.clone(),
                    heading: if extended { res.heading.clone() } else { None },
                    source: None,
                });
                issues.extend(article_issue(&res, full_match));
            }
        }

        // 1b. Citations the explicit pattern cannot read: numerals ("art. 431.1"), court
        //     abbreviations ("del CPP"), lists and chains that share one norm.
        if extended {
            for found in self.extended_citations(text, &settled_starts) {
                match found {
                    ExtendedCitation::Unchecked(mention) => unchecked.push(mention),
                    ExtendedCitation::Checked { res, quote, guess } => {
                        // A guessed reading may confirm an article, never accuse one of not
                        // existing.
                        if let (Some(reason), ArticleStatus::Missing) = (guess, &res.status) {
                            unchecked.push(UncheckedMention {
                                quote,
                                reason: reason.to_string(),
                                norm: None,
                                last_number: None,
                                as_of: None,
                            });
                            continue;
                        }
                        if !seen_refs.insert((res.law_id.clone(), res.article.clone())) {
                            continue;
                        }
                        verified.push(VerifiedCitation {
                            law_id: res.law_id.clone(),
                            article: res.article.clone(),
                            status: res.status.clone(),
                            quote: quote.clone(),
                            text_level: res.text_level.clone(),
                            spij_url: res.spij_url.clone(),
                            heading: res.heading.clone(),
                            source: None,
                        });
                        issues.extend(article_issue(&res, &quote));
                    }
                }
            }
        }

        // 2. Repealed laws cited anywhere in text
        issues.extend(self.repealed_law_mentions(text)?);

        // 3. Extinct / renamed Peruvian agencies
        let mut stmt_ag = self.conn.prepare(
            "SELECT regex, old_name, current_name, note, spij_id FROM stale_agencies",
        )?;
        let ag_rows = stmt_ag.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        for row in ag_rows.flatten() {
            let (rx_str, old_name, current_name, note, spij_id) = row;
            if let Ok(rx) = Regex::new(&format!("(?i){rx_str}")) {
                if let Some(m) = rx.find(text) {
                    issues.push(CitationIssue {
                        level: "warning".to_string(),
                        kind: "stale_agency".to_string(),
                        title: format!("Entidad reemplazada: {old_name}"),
                        quote: m.as_str().to_string(),
                        law_id: None,
                        article: None,
                        explanation: note,
                        suggestion: Some(format!("Reemplazar por: {current_name}")),
                        spij_url: if spij_id.is_empty() {
                            None
                        } else {
                            Some(format!("{SPIJ_BASE}{spij_id}"))
                        },
                    });
                }
            }
        }

        let mentions_count = verified.len() + unchecked.len();
        let notice = if !extended {
            None
        } else if !unchecked.is_empty() {
            Some(format!(
                "Menciones de artículos detectadas: {mentions_count}; sin verificar: {} (ver `unchecked`). \
                 Los contadores en cero no significan que el texto esté libre de errores.",
                unchecked.len()
            ))
        } else if mentions_count == 0 {
            Some(
                "No se detectó ninguna cita de artículo en el texto: no hay nada verificado. \
                 Esto no equivale a un texto sin errores."
                    .to_string(),
            )
        } else {
            None
        };

        Ok(build_report(meta.snapshot_date, issues, verified, unchecked, notice))
    }

    /// One warning per repealed law the text names.
    fn repealed_law_mentions(&self, text: &str) -> Result<Vec<CitationIssue>> {
        let mut issues = Vec::new();
        let mut stmt_rep = self.conn.prepare(
            "SELECT id, regex, label, replaced_by, spij_id FROM repealed_laws",
        )?;
        let rep_rows = stmt_rep.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        for row in rep_rows.flatten() {
            let (id, rx_str, label, replaced_by, spij_id) = row;
            if let Ok(rx) = Regex::new(&format!("(?i){rx_str}")) {
                if let Some(m) = rx.find(text) {
                    issues.push(CitationIssue {
                        level: "warning".to_string(),
                        kind: "repealed_law_mention".to_string(),
                        title: format!("Norma derogada mencionada: {id}"),
                        quote: m.as_str().to_string(),
                        law_id: Some(id),
                        article: None,
                        explanation: format!("{label} se encuentra derogada."),
                        suggestion: Some(format!("Norma vigente sustituta: {replaced_by}")),
                        spij_url: if spij_id.is_empty() {
                            None
                        } else {
                            Some(format!("{SPIJ_BASE}{spij_id}"))
                        },
                    });
                }
            }
        }
        Ok(issues)
    }

    /// Verify the citations the caller read from a text, one outcome per citation: each one ends
    /// up in `verified_citations` or in `unchecked`.
    ///
    /// With `text`, every quote must appear in it literally, and lex7 also reads the text on its
    /// own: a citation it finds that the list left out is verified and marked `source: "text"`,
    /// and an article mention neither side could place stays in `unchecked`.
    pub fn verify_citation_list(&self, citations: &[CitedArticle], text: Option<&str>) -> Result<VerifyReport> {
        let read = self.verify(text.unwrap_or(""), true)?;
        let mut issues = read.issues;
        let mut verified = read.verified_citations;
        for citation in &mut verified {
            citation.source = Some("text".to_string());
        }
        let mut unchecked: Vec<UncheckedMention> = Vec::new();
        let haystack = text.map(squash);
        let mut listed: HashSet<(String, String)> = HashSet::new();
        // Article numbers the list accounts for, whatever became of them.
        let mut listed_numbers: HashSet<String> = HashSet::new();
        // The passages the list read, by article: there the caller's reading replaces lex7's own.
        let mut listed_passages: Vec<(String, String)> = Vec::new();

        for cited in citations {
            let article = listed_article_key(&cited.article);
            let quote = cited.quote.trim();
            let label = if quote.is_empty() {
                format!("art. {} — {}", cited.article.trim(), cited.law.trim())
            } else {
                quote.to_string()
            };
            listed_numbers.insert(article.clone());
            if article.is_empty() {
                unchecked.push(UncheckedMention { quote: label, reason: "article_ambiguous".to_string(), norm: None, last_number: None, as_of: None });
                continue;
            }
            // A citation that is not in the document is not verified, however real the article.
            if let Some(haystack) = &haystack {
                if quote.is_empty() || !haystack.contains(&squash(quote)) {
                    unchecked.push(UncheckedMention { quote: label, reason: "quote_not_in_text".to_string(), norm: None, last_number: None, as_of: None });
                    continue;
                }
            }
            if !quote.is_empty() {
                listed_passages.push((article.clone(), squash(quote)));
            }
            let law = cited.law.trim();
            let law = LAW_ABBREVIATIONS
                .iter()
                .find(|(abbr, _)| *abbr == law)
                .map_or(law, |(_, id)| *id);
            // A name that only resembles a norm of the index is a different norm.
            let placed = self.place_norm(law);
            // A name that gives a kind and number is the norm with that number, whatever else
            // it resembles: "Ley 29733, Ley de Protección de Datos Personales" is the law, not
            // the regulation whose title repeats those words.
            let found = match placed.norm.as_ref().and_then(|norm| norm.law_id.as_deref()) {
                Some(law_id) => self.get_article(law_id, &article).ok(),
                None if placed.decree => None,
                None => match self.confident_norm(law)? {
                    Some(norm) => self.get_article(&norm.id, &article).ok(),
                    None => None,
                },
            };
            let Some(res) = found else {
                // Not a norm of the index; it may still be one known to be repealed.
                let repealed = self.repealed_law_mentions(law)?.into_iter().next();
                let reason = if repealed.is_some() { "norm_repealed" } else { placed.reason };
                if let Some(mut issue) = repealed {
                    if !issues.iter().any(|i| i.kind == issue.kind && i.law_id == issue.law_id) {
                        issue.quote = label.clone();
                        issues.push(issue);
                    }
                }
                unchecked.push(UncheckedMention {
                    quote: label,
                    reason: reason.to_string(),
                    norm: placed.norm,
                    last_number: placed.last_number,
                    as_of: placed.as_of,
                });
                continue;
            };
            if !listed.insert((res.law_id.clone(), res.article.clone())) {
                continue;
            }
            if let Some(same) = verified
                .iter_mut()
                .find(|v| v.law_id == res.law_id && v.article == res.article)
            {
                same.source = Some("list".to_string());
                continue;
            }
            issues.extend(article_issue(&res, &label));
            verified.push(VerifiedCitation {
                law_id: res.law_id,
                article: res.article,
                status: res.status,
                quote: label,
                text_level: res.text_level.clone(),
                spij_url: res.spij_url,
                heading: res.heading,
                source: Some("list".to_string()),
            });
        }

        // Where the caller read a passage as another norm, lex7's own reading of it is dropped:
        // "artículo 5 del Código Procesal Constitucional" may be the 2004 code, not today's.
        let superseded = |citation: &VerifiedCitation| {
            let read = squash(&citation.quote);
            citation.source.as_deref() == Some("text")
                && listed_passages
                    .iter()
                    .any(|(article, passage)| *article == citation.article && (passage.contains(&read) || read.contains(passage)))
        };
        let dropped: HashSet<(String, String)> = verified
            .iter()
            .filter(|c| superseded(c))
            .map(|c| (c.law_id.clone(), c.article.clone()))
            .collect();
        verified.retain(|c| !dropped.contains(&(c.law_id.clone(), c.article.clone())));
        issues.retain(|i| match (&i.law_id, &i.article) {
            (Some(law), Some(article)) => !dropped.contains(&(law.clone(), article.clone())),
            _ => true,
        });

        // What lex7 could not place on its own stays listed unless the caller accounted for it.
        for mention in read.unchecked {
            let numbers = mention_numbers(&mention.quote);
            if !numbers.is_empty() && numbers.iter().all(|n| listed_numbers.contains(n)) {
                continue;
            }
            unchecked.push(mention);
        }

        let left_out = verified.iter().filter(|v| v.source.as_deref() == Some("text")).count();
        let mut notes: Vec<String> = Vec::new();
        if text.is_none() {
            notes.push(
                "No se envió `text`: no se comprobó que las citas estén en el documento ni que la lista esté completa."
                    .to_string(),
            );
        }
        if left_out > 0 {
            notes.push(format!(
                "lex7 leyó en el texto {left_out} cita(s) que la lista no traía (`source: \"text\"`)."
            ));
        }
        if !unchecked.is_empty() {
            notes.push(format!(
                "Sin verificar: {} (ver `unchecked`). Los contadores en cero no significan que el texto esté libre de errores.",
                unchecked.len()
            ));
        }
        if verified.is_empty() && unchecked.is_empty() {
            notes.push("No hay ninguna cita verificada. Esto no equivale a un texto sin errores.".to_string());
        }
        let notice = if notes.is_empty() { None } else { Some(notes.join(" ")) };

        Ok(build_report(read.snapshot, issues, verified, unchecked, notice))
    }

    /// An article of the norm a text names. A name that gives a kind and number is the norm the
    /// catalog lists under it, whatever else it resembles: "D.S. 016-2024-PCM" is not the
    /// D.S. 016-2024-JUS the index holds. Without a catalog, the norm is looked up by name alone.
    fn article_of_named_norm(&self, name: &str, article: &str) -> Option<RefCheckResult> {
        let placed = self.place_norm(name);
        match placed.norm.as_ref().and_then(|norm| norm.law_id.as_deref()) {
            Some(law_id) => self.get_article(law_id, article).ok(),
            None if placed.decree => None,
            None => self.get_article(name, article).ok(),
        }
    }

    /// Why a norm the article index does not hold cannot be checked: SPIJ lists it and there is
    /// no text for it (the norm comes back), SPIJ lists no such norm, or the catalog cannot tell.
    fn place_norm(&self, name: &str) -> PlacedNorm {
        let lookup = self.catalog_lookup(name);
        let decree = lookup.names_a_decree();
        let placed = |reason| PlacedNorm { decree, reason, norm: None, last_number: None, as_of: None };
        match lookup {
            CatalogLookup::Listed(found) => PlacedNorm {
                norm: found.into_iter().next(),
                ..placed("norm_without_text")
            },
            CatalogLookup::NotListed { last_number, as_of, .. } => PlacedNorm {
                last_number: Some(last_number),
                as_of: Some(as_of),
                ..placed("norm_not_listed")
            },
            CatalogLookup::Undetermined { .. } | CatalogLookup::Unknown => placed("norm_not_in_index"),
        }
    }

    /// Reads the citations the explicit pattern misses and looks each one up. A mention whose
    /// norm cannot be told from the text comes back unchecked, never guessed.
    fn extended_citations(&self, text: &str, settled_starts: &HashSet<usize>) -> Vec<ExtendedCitation> {
        let patterns = extended_patterns();
        let mentions: Vec<regex::Captures<'_>> = patterns.mention.captures_iter(text).collect();
        let spans: Vec<(usize, usize)> = mentions
            .iter()
            .map(|cap| cap.get(0).map(|m| (m.start(), m.end())).unwrap_or((0, 0)))
            .collect();

        // The norm of each mention, resolved right to left so a chain can inherit from the next one:
        // (what to look up, where its name ends in the text, whether it was inherited).
        let mut norms: Vec<Option<(String, usize, bool)>> = vec![None; mentions.len()];
        // Where a norm written out by kind and number ends. Such a norm is the one the catalog
        // lists under that number, never one whose name merely resembles it.
        let mut by_number: HashSet<usize> = HashSet::new();
        let has_catalog = self.has_catalog();
        for i in (0..mentions.len()).rev() {
            let (_, end) = spans[i];
            let next_start = spans.get(i + 1).map(|span| span.0);
            let direct = patterns.norm_after.captures(&text[end..]).and_then(|cap| {
                let mid = cap.name("mid").map(|m| m.as_str()).unwrap_or("");
                let mid_norm = normalize_text(mid);
                if BRIDGE_GUARDS.iter().any(|kw| mid_norm.contains(kw)) {
                    return None;
                }
                let whole = cap.get(0)?;
                let (query, norm_start) = if let Some(name) = cap.name("law") {
                    (name.as_str().to_string(), name.start())
                } else {
                    let abbr = cap.name("abbr")?;
                    // Without "del", an abbreviation only binds when it follows the article directly.
                    let bare = cap.name("prep").is_none();
                    if bare && !mid.chars().all(|c| c.is_whitespace() || matches!(c, ',' | '(' | ')')) {
                        return None;
                    }
                    let id = LAW_ABBREVIATIONS.iter().find(|(a, _)| *a == abbr.as_str())?.1;
                    (id.to_string(), abbr.start())
                };
                // A norm that sits past the next mention belongs to that mention first.
                if next_start.is_some_and(|next| end + norm_start > next) {
                    return None;
                }
                Some((query, end + whole.end(), false))
            });
            // A norm written out by kind and number ("del Decreto Legislativo N° 1341"), which
            // the names above do not spell.
            let direct = direct.or_else(|| {
                if !has_catalog {
                    return None;
                }
                let span = crate::catalog::designation_after(&text[end..])?;
                if next_start.is_some_and(|next| end + span.start > next) {
                    return None;
                }
                by_number.insert(end + span.end);
                Some((text[end + span.start..end + span.end].to_string(), end + span.end, false))
            });
            norms[i] = direct.or_else(|| {
                let next = next_start?;
                let gap = &text[end..next];
                if gap.len() > 60 || !patterns.chain.is_match(gap) {
                    return None;
                }
                norms[i + 1].clone().map(|(query, norm_end, _)| (query, norm_end, true))
            });
        }

        let mut out = Vec::new();
        for (i, cap) in mentions.iter().enumerate() {
            let (start, end) = spans[i];
            let Some((query, norm_end, inherited)) = &norms[i] else {
                if !settled_starts.contains(&start) {
                    out.push(ExtendedCitation::Unchecked(UncheckedMention {
                        quote: excerpt(text, start, end + 40),
                        reason: "norm_not_identified".to_string(),
                        norm: None,
                        last_number: None,
                        as_of: None,
                    }));
                }
                continue;
            };
            let quote = if *inherited {
                excerpt(text, start, end)
            } else {
                excerpt(text, start, *norm_end)
            };
            let numbers = cap.name("nums").map(|m| m.as_str()).unwrap_or("");
            for number in patterns.number.find_iter(numbers) {
                // A Roman numeral on its own ("art. VI del Código Procesal Constitucional") is
                // read as an article of the preliminary title, the only place codes use them.
                let bare_roman = patterns.bare_roman.is_match(number.as_str());
                let article = if bare_roman {
                    format!("TP-{}", number.as_str())
                } else {
                    patterns
                        .base_number
                        .find(number.as_str())
                        .map(|m| m.as_str())
                        .unwrap_or(number.as_str())
                        .to_string()
                };
                let guess = if *inherited {
                    Some("norm_ambiguous")
                } else if bare_roman {
                    Some("article_ambiguous")
                } else {
                    None
                };
                // "la Ley 2015-2016" is a span of years: its number is not a norm's.
                let mut after = text[*norm_end..].chars();
                let spans_years = matches!(after.next(), Some('-' | '–')) && after.next().is_some_and(|c| c.is_ascii_digit());
                let placed = if spans_years { self.place_norm("") } else { self.place_norm(query) };
                // A name that gives a kind and number is the norm the catalog lists under it.
                let found = match placed.norm.as_ref().and_then(|norm| norm.law_id.as_deref()) {
                    Some(law_id) => self.get_article(law_id, &article).ok(),
                    None if placed.decree || by_number.contains(norm_end) => None,
                    None => self.get_article(query, &article).ok(),
                };
                match found {
                    Some(res) => out.push(ExtendedCitation::Checked {
                        res: Box::new(res),
                        quote: quote.clone(),
                        guess,
                    }),
                    None => {
                        out.push(ExtendedCitation::Unchecked(UncheckedMention {
                            quote: quote.clone(),
                            reason: placed.reason.to_string(),
                            norm: placed.norm,
                            last_number: placed.last_number,
                            as_of: placed.as_of,
                        }));
                    }
                }
            }
        }
        out
    }

    pub fn query_congreso(
        &self,
        query: Option<&str>,
        pl: Option<&str>,
        law_filter: Option<&str>,
        limit: usize,
    ) -> Result<CongressQueryResult> {
        let resolved_law = match law_filter {
            Some(lq) if !lq.trim().is_empty() => {
                self.resolve_norm(lq, 1)?.into_iter().next().map(|n| n.id)
            }
            _ => None,
        };
        let pl_norm = pl.map(|s| s.trim().to_uppercase());
        let q_norm = query.map(normalize_text).filter(|s| !s.is_empty());

        let mut stmt_f = self.conn.prepare(
            "SELECT id, pls_json, category, severity, title, law_id, law_art, law_quote, explanation, impact, issue_no, issue_state
             FROM congreso_findings ORDER BY COALESCE(issue_no, 999), id",
        )?;
        let all_findings: Vec<CongressFindingRecord> = stmt_f
            .query_map([], |r| {
                let pls_json: String = r.get(1)?;
                let pls: Vec<String> = serde_json::from_str(&pls_json).unwrap_or_default();
                Ok(CongressFindingRecord {
                    id: r.get(0)?,
                    pls,
                    category: r.get(2)?,
                    severity: r.get(3)?,
                    title: r.get(4)?,
                    law_id: r.get(5)?,
                    law_art: r.get(6)?,
                    law_quote: r.get(7)?,
                    explanation: r.get(8)?,
                    impact: r.get(9)?,
                    issue_no: r.get(10)?,
                    issue_state: r.get(11)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let findings: Vec<CongressFindingRecord> = all_findings
            .into_iter()
            .filter(|f| {
                if let Some(ref p) = pl_norm {
                    if !f.pls.iter().any(|x| x.to_uppercase().contains(p)) {
                        return false;
                    }
                }
                if let Some(ref lid) = resolved_law {
                    if f.law_id.as_deref() != Some(lid.as_str()) {
                        return false;
                    }
                }
                if let Some(ref q) = q_norm {
                    let hay = normalize_text(&format!(
                        "{} {} {} {}",
                        f.title,
                        f.explanation,
                        f.impact,
                        f.pls.join(" ")
                    ));
                    if !q.split_whitespace().all(|t| hay.contains(t)) {
                        return false;
                    }
                }
                true
            })
            .take(limit)
            .collect();

        let mut stmt_b = self.conn.prepare(
            "SELECT id, camara, estado, grupo, autor, stage, fecha, portal, pdf, titulo, findings_count
             FROM congreso_bills ORDER BY findings_count DESC, id",
        )?;
        let all_bills: Vec<CongressBillRecord> = stmt_b
            .query_map([], |r| {
                Ok(CongressBillRecord {
                    id: r.get(0)?,
                    camara: r.get(1)?,
                    estado: r.get(2)?,
                    grupo: r.get(3)?,
                    autor: r.get(4)?,
                    stage: r.get(5)?,
                    fecha: r.get(6)?,
                    portal: r.get(7)?,
                    pdf: r.get(8)?,
                    titulo: r.get(9)?,
                    findings_count: r.get(10)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let bills: Vec<CongressBillRecord> = all_bills
            .into_iter()
            .filter(|b| {
                if let Some(ref p) = pl_norm {
                    if !b.id.to_uppercase().contains(p) {
                        return false;
                    }
                }
                if let Some(ref q) = q_norm {
                    let hay = normalize_text(&format!(
                        "{} {} {} {}",
                        b.id, b.titulo, b.autor, b.grupo
                    ));
                    if !q.split_whitespace().all(|t| hay.contains(t)) {
                        return false;
                    }
                }
                true
            })
            .take(limit)
            .collect();

        Ok(CongressQueryResult {
            total_findings: findings.len(),
            total_bills: bills.len(),
            findings,
            bills,
        })
    }
}

/// The issue a looked-up article raises, if any: it does not exist, or it is repealed.
fn article_issue(res: &RefCheckResult, quote: &str) -> Option<CitationIssue> {
    match res.status {
        ArticleStatus::Missing => Some(CitationIssue {
            level: "critical".to_string(),
            kind: "missing_article".to_string(),
            title: format!("Artículo inexistente: {} art. {}", res.law_id, res.article),
            quote: quote.to_string(),
            law_id: Some(res.law_id.clone()),
            article: Some(res.article.clone()),
            explanation: res.explanation.clone(),
            suggestion: Some(if res.reason == "beyond_preliminary_title" {
                "Verifica el numeral: el Título Preliminar de esta norma es más corto.".to_string()
            } else {
                format!(
                    "Verifica la numeración vigente (último artículo registrado: {}).",
                    res.max_num
                )
            }),
            spij_url: Some(res.spij_url.clone()),
        }),
        ArticleStatus::Repealed => Some(CitationIssue {
            level: "critical".to_string(),
            kind: if res.reason == "law_repealed" {
                "repealed_law_ref".to_string()
            } else {
                "repealed_article".to_string()
            },
            title: format!("Cita derogada: {} art. {}", res.law_id, res.article),
            quote: quote.to_string(),
            law_id: Some(res.law_id.clone()),
            article: Some(res.article.clone()),
            explanation: res.explanation.clone(),
            suggestion: res.replaced_by.as_ref().map(|r| format!("Reemplazada por: {r}")),
            spij_url: Some(res.spij_url.clone()),
        }),
        ArticleStatus::InForce | ArticleStatus::Unverifiable => None,
    }
}

fn build_report(
    snapshot: String,
    issues: Vec<CitationIssue>,
    verified: Vec<VerifiedCitation>,
    unchecked: Vec<UncheckedMention>,
    notice: Option<String>,
) -> VerifyReport {
    VerifyReport {
        snapshot,
        critical_count: issues.iter().filter(|i| i.level == "critical").count(),
        warning_count: issues.iter().filter(|i| i.level == "warning").count(),
        live_citations_count: verified.iter().filter(|v| v.status == ArticleStatus::InForce).count(),
        unverifiable_count: verified
            .iter()
            .filter(|v| v.status == ArticleStatus::Unverifiable)
            .count(),
        mentions_count: verified.len() + unchecked.len(),
        unchecked_count: unchecked.len(),
        notice,
        issues,
        verified_citations: verified,
        unchecked,
    }
}

/// Lower-cased with every run of whitespace as one space, to compare a quote with its text.
fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The article a caller named, without its subdivisions: "431.1" and "431, inciso 1" are 431.
fn listed_article_key(raw: &str) -> String {
    let key = normalize_art_key(raw);
    if key.starts_with("TP-") {
        return key;
    }
    static NUMBER: OnceLock<Regex> = OnceLock::new();
    let number = NUMBER.get_or_init(|| Regex::new(r"\d{1,4}(?:-[A-Z]{1,2}\b)?").expect("article number pattern"));
    number.find(&key).map_or(key.clone(), |m| m.as_str().to_string())
}

/// The articles a mention names: "artículos 268, 269 y 270" gives all three.
fn mention_numbers(quote: &str) -> Vec<String> {
    let patterns = extended_patterns();
    let Some(numbers) = patterns.mention.captures(quote).and_then(|cap| cap.name("nums")) else {
        return Vec::new();
    };
    patterns
        .number
        .find_iter(numbers.as_str())
        .map(|number| listed_article_key(number.as_str()))
        .collect()
}

enum ExtendedCitation {
    Checked {
        res: Box<RefCheckResult>,
        quote: String,
        /// Set when the norm or the article was inferred: the reason to report if it is missing.
        guess: Option<&'static str>,
    },
    Unchecked(UncheckedMention),
}

struct ExtendedPatterns {
    /// "artículo 255.2", "arts. 268, 269 y 270": the word and every number that follows it.
    mention: Regex,
    number: Regex,
    /// The article itself, without numerals: "431" in "431.1".
    base_number: Regex,
    /// A Roman numeral with no "del Título Preliminar" after it.
    bare_roman: Regex,
    /// The norm an article belongs to, read from the text right after the mention.
    norm_after: Regex,
    /// What may join two mentions that share one norm: "y", "concordante con el".
    chain: Regex,
}

fn extended_patterns() -> &'static ExtendedPatterns {
    static PATTERNS: OnceLock<ExtendedPatterns> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let abbreviations = LAW_ABBREVIATIONS
            .iter()
            .map(|(abbr, _)| match abbr.strip_suffix('.') {
                Some(stem) => format!(r"{}\.", regex::escape(stem)),
                None => format!(r"{}\b", regex::escape(abbr)),
            })
            .collect::<Vec<_>>()
            .join("|");
        let mention = [
            r"(?i)\b(?:art[ií]culos?|arts?\.?)\s*(?P<nums>",
            ART_NUM,
            r"(?:(?:\s*,\s*|\s+(?:y|e|al)\s+)",
            ART_NUM,
            r")*)",
        ]
        .concat();
        // Up to 45 characters of the same sentence may sit in between ("inciso 5,", "inc. 3 del").
        let norm_after = [
            r"^(?P<mid>(?:(?i:incs?|nums?|lits?|ap|p[aá]rr|ord)\.|[^.;\n]){0,45}?)",
            r"(?:(?i:\b(?:de\s+la\s+|del\s+|de\s+)(?:nuev[oa]\s+)?)(?P<law>(?i:",
            LAW_NAMES,
            r"))|(?P<prep>(?i:\b(?:de\s+la\s+|del\s+|de\s+)))?\b(?P<abbr>",
            &abbreviations,
            r"))",
        ]
        .concat();
        ExtendedPatterns {
            mention: Regex::new(&mention).expect("mention pattern"),
            number: Regex::new(&["(?i)", ART_NUM].concat()).expect("number pattern"),
            base_number: Regex::new(r"^\d{1,4}(?:-[A-Za-z]{1,2})?").expect("base number pattern"),
            bare_roman: Regex::new(r"^[IVXL]{1,6}$").expect("roman numeral pattern"),
            norm_after: Regex::new(&norm_after).expect("norm pattern"),
            chain: Regex::new(
                r"(?i)^\s*(?:,\s*|,?\s*(?:y|e|o)\s+|,?\s*(?:concordante|concordad[oa]s?|en\s+concordancia|en\s+relaci[oó]n|en\s+conexi[oó]n)\s+con\s+)(?:(?:el|la|los|las)\s+)?$",
            )
            .expect("chain pattern"),
        }
    })
}

/// `text[start..end]` on character boundaries, capped at the end of the text and of the line.
fn excerpt(text: &str, start: usize, end: usize) -> String {
    let mut end = end.min(text.len());
    while !text.is_char_boundary(end) {
        end += 1;
    }
    let mut slice = &text[start..end];
    // The cut landed inside a word: drop that word.
    let mid_word = slice.ends_with(char::is_alphanumeric) && text[end..].starts_with(char::is_alphanumeric);
    if mid_word {
        if let Some(space) = slice.rfind(char::is_whitespace) {
            slice = &slice[..space];
        }
    }
    slice.lines().next().unwrap_or(slice).trim().to_string()
}

pub fn normalize_art_key(raw: &str) -> String {
    let mut s = raw.trim().to_uppercase();
    for prefix in ["ARTÍCULO ", "ARTICULO ", "ART. ", "ART ", "ARTS. ", "NORMA "] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim().to_string();
        }
    }
    if let Some(tp) = preliminary_title_key(&s) {
        return tp;
    }
    s = s.replace(['°', 'º'], "");
    s = s.replace(" - ", "-").replace(" -", "-").replace("- ", "-");
    if s == "ÚNICO" || s == "UNICO" {
        return "UNICO".to_string();
    }
    s.trim().to_string()
}

/// Título Preliminar designations in the forms people write them: `TP-VI`, `VI`, `VI del Título
/// Preliminar`, `Título Preliminar, artículo VI`, `T.P. VI`. Input is already upper-cased.
fn preliminary_title_key(s: &str) -> Option<String> {
    static FORMS: OnceLock<[Regex; 3]> = OnceLock::new();
    static ROMAN_OK: OnceLock<Regex> = OnceLock::new();
    const TP: &str = r"(?:T[IÍ]TULO\s+PRELIMINAR|T\.\s?P\.|TP)";
    let forms = FORMS.get_or_init(|| {
        [
            Regex::new(&format!(r"^{TP}[\s.,\-]*(?:ART[IÍ]CULO\s+)?([IVXL]{{1,6}})\.?$")).unwrap(),
            Regex::new(&format!(r"^([IVXL]{{1,6}})\.?\s*(?:DEL\s+)?{TP}\.?$")).unwrap(),
            Regex::new(r"^([IVXL]{1,6})\.?$").unwrap(),
        ]
    });
    let roman_ok = ROMAN_OK.get_or_init(|| Regex::new(r"^X{0,2}(?:IX|IV|V?I{0,3})$").unwrap());
    let roman = forms.iter().find_map(|rx| rx.captures(s))?.get(1)?.as_str();
    roman_ok.is_match(roman).then(|| format!("TP-{roman}"))
}

pub fn normalize_text(s: &str) -> String {
    let nfd: String = s
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect();
    let mut out = String::with_capacity(nfd.len());
    let mut prev_space = true;
    for c in nfd.chars() {
        if c.is_alphanumeric() {
            for lc in c.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

fn compact_norm_id(s: &str) -> String {
    let mut norm = normalize_text(s);
    // Normalize common Peruvian prefixes so "D.S. N.° 006-2026-JUS" == "DS-006-2026-JUS"
    norm = norm
        .replace("decreto supremo", "ds")
        .replace("decreto legislativo", "dl")
        .replace("d leg", "dl")
        .replace("d s", "ds")
        .replace("d l", "dl")
        .replace("r m", "rm")
        .replace("resolucion ministerial", "rm")
        .replace("ley organica", "ley")
        .replace(" nro ", " ")
        .replace(" no ", " ")
        .replace(" n ", " ");
    norm.chars().filter(|c| c.is_alphanumeric()).collect()
}

fn is_stopword(t: &str) -> bool {
    matches!(
        t,
        "de" | "del" | "la" | "las" | "el" | "los" | "en" | "por" | "para" | "con" | "que" | "no"
    )
}

fn strip_leading_zeros(s: &str) -> String {
    let trimmed = s.trim_start_matches('0');
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Any word may match; bm25 puts the articles that match more of them first. Requiring every
/// word returned nothing for questions written as a lawyer would ask them.
pub(crate) fn build_fts_query(q: &str) -> String {
    normalize_text(q)
        .split_whitespace()
        .filter(|t| t.len() >= 2 && !is_stopword(t))
        .map(|t| format!("\"{t}\"*"))
        .collect::<Vec<_>>()
        .join(" OR ")
}

fn roman_val(s: &str) -> i32 {
    let mut total = 0;
    let mut prev = 0;
    for c in s.chars().rev() {
        let v = match c {
            'I' => 1,
            'V' => 5,
            'X' => 10,
            'L' => 50,
            _ => 0,
        };
        if v < prev {
            total -= v;
        } else {
            total += v;
            prev = v;
        }
    }
    total
}

const SCHEMA_SQL: &str = r#"
CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE laws (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    short_name TEXT NOT NULL,
    spij_id TEXT NOT NULL,
    spij_url TEXT NOT NULL,
    status TEXT NOT NULL,
    replaced_by TEXT,
    max_num INTEGER NOT NULL,
    max_int INTEGER NOT NULL,
    tp_max TEXT NOT NULL,
    index_complete INTEGER NOT NULL,
    aliases_json TEXT NOT NULL
);

CREATE TABLE articles (
    law_id TEXT NOT NULL,
    art_num TEXT NOT NULL,
    status TEXT NOT NULL,
    heading TEXT NOT NULL,
    body TEXT NOT NULL,
    PRIMARY KEY (law_id, art_num)
);

CREATE VIRTUAL TABLE articles_fts USING fts5(
    law_id UNINDEXED,
    art_num UNINDEXED,
    status UNINDEXED,
    title,
    heading,
    body,
    tokenize='unicode61 remove_diacritics 2'
);

-- Norms and articles whose text was read from SPIJ without leyes-pe's checks.
CREATE TABLE read_norms (
    law_id TEXT PRIMARY KEY,
    extends INTEGER NOT NULL,
    why TEXT NOT NULL
);

CREATE TABLE read_articles (
    law_id TEXT NOT NULL,
    art_num TEXT NOT NULL,
    spij_id TEXT NOT NULL,
    PRIMARY KEY (law_id, art_num)
);

CREATE TABLE repealed_laws (
    id TEXT PRIMARY KEY,
    regex TEXT NOT NULL,
    label TEXT NOT NULL,
    replaced_by TEXT NOT NULL,
    spij_id TEXT NOT NULL,
    replaced_spij TEXT NOT NULL
);

CREATE TABLE stale_agencies (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    regex TEXT NOT NULL,
    old_name TEXT NOT NULL,
    current_name TEXT NOT NULL,
    note TEXT NOT NULL,
    spij_id TEXT NOT NULL
);

CREATE TABLE congreso_findings (
    id TEXT PRIMARY KEY,
    pls_json TEXT NOT NULL,
    category TEXT NOT NULL,
    severity TEXT NOT NULL,
    title TEXT NOT NULL,
    law_id TEXT,
    law_art TEXT,
    law_quote TEXT,
    explanation TEXT NOT NULL,
    impact TEXT NOT NULL,
    issue_no INTEGER,
    issue_state TEXT
);

CREATE TABLE congreso_bills (
    id TEXT PRIMARY KEY,
    camara TEXT NOT NULL,
    estado TEXT NOT NULL,
    grupo TEXT NOT NULL,
    autor TEXT NOT NULL,
    stage TEXT NOT NULL,
    fecha TEXT NOT NULL,
    portal TEXT NOT NULL,
    pdf TEXT NOT NULL,
    titulo TEXT NOT NULL,
    findings_count INTEGER NOT NULL
);

CREATE VIRTUAL TABLE congreso_fts USING fts5(
    kind UNINDEXED,
    ref_id UNINDEXED,
    title,
    body,
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TABLE article_findings (
    law_id TEXT NOT NULL,
    art_num TEXT NOT NULL,
    finding_id TEXT NOT NULL,
    origin TEXT NOT NULL,
    kind TEXT NOT NULL,
    severity TEXT NOT NULL,
    title TEXT NOT NULL,
    summary TEXT NOT NULL,
    impact TEXT,
    quote TEXT,
    theorems_json TEXT NOT NULL,
    PRIMARY KEY (law_id, art_num, finding_id, origin)
);

CREATE INDEX idx_article_findings_law_art ON article_findings (law_id, art_num);

-- Every norm SPIJ lists, with or without text in `articles`. Empty when no catalog was ingested.
CREATE TABLE norms (
    spij_id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    number TEXT NOT NULL,
    number_key TEXT NOT NULL,
    title TEXT NOT NULL,
    published TEXT,
    issuer TEXT NOT NULL,
    fund TEXT NOT NULL,
    level INTEGER NOT NULL,
    law_id TEXT,
    -- The numbering the norm belongs to and its place in it; NULL when its number carries none.
    series TEXT,
    seq INTEGER
);

CREATE INDEX idx_norms_number ON norms (number_key);
CREATE INDEX idx_norms_series ON norms (series, seq);

-- The kinds the catalog walked in full, with the count SPIJ declared for each.
CREATE TABLE catalog_kinds (
    kind TEXT NOT NULL,
    fund TEXT NOT NULL,
    declared INTEGER NOT NULL,
    fetched INTEGER NOT NULL,
    PRIMARY KEY (kind, fund)
);
"#;

fn resolve_theorem_ref(name: &str, locs: &HashMap<String, (String, i64)>) -> LeanTheoremRef {
    if let Some((file, line)) = locs.get(name) {
        return LeanTheoremRef {
            name: name.to_string(),
            file: Some(file.clone()),
            line: Some(*line),
            github_url: Some(format!("{LEYES_PE_BLOB_BASE}{file}#L{line}")),
        };
    }
    // Support short suffix names like "ley32069_art89_3_mype_unsat_range"
    if let Some((full, (file, line))) = locs
        .iter()
        .find(|(k, _)| k.ends_with(&format!(".{name}")))
    {
        return LeanTheoremRef {
            name: full.clone(),
            file: Some(file.clone()),
            line: Some(*line),
            github_url: Some(format!("{LEYES_PE_BLOB_BASE}{file}#L{line}")),
        };
    }
    LeanTheoremRef {
        name: name.to_string(),
        file: None,
        line: None,
        github_url: None,
    }
}

fn ingest_article_findings(tx: &rusqlite::Transaction<'_>, snapshot_dir: &Path) -> Result<()> {
    let mut locs: HashMap<String, (String, i64)> = HashMap::new();
    let locs_path = snapshot_dir.join("theorem_locs.json");
    if locs_path.exists() {
        let raw: Value = serde_json::from_str(&fs::read_to_string(locs_path)?)?;
        if let Some(map) = raw.as_object() {
            for (name, v) in map {
                if let (Some(file), Some(line)) = (v["file"].as_str(), v["line"].as_i64()) {
                    locs.insert(name.clone(), (file.to_string(), line));
                }
            }
        }
    }

    let mut finding_theorems: HashMap<String, Vec<String>> = HashMap::new();
    let ft_path = snapshot_dir.join("finding_theorems.json");
    if ft_path.exists() {
        let raw: Value = serde_json::from_str(&fs::read_to_string(ft_path)?)?;
        if let Some(map) = raw.as_object() {
            for (fid, v) in map {
                if let Some(arr) = v.as_array() {
                    let names = arr
                        .iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect();
                    finding_theorems.insert(fid.clone(), names);
                }
            }
        }
    }

    let mut stmt = tx.prepare(
        "INSERT OR REPLACE INTO article_findings
         (law_id, art_num, finding_id, origin, kind, severity, title, summary, impact, quote, theorems_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?;

    // 1. Automated Lean-proved findings (findings.json)
    let findings_path = snapshot_dir.join("findings.json");
    if findings_path.exists() {
        let raw: Value = serde_json::from_str(&fs::read_to_string(findings_path)?)?;
        let items = raw
            .as_array()
            .or_else(|| raw["findings"].as_array())
            .cloned()
            .unwrap_or_default();
        for f in items {
            let id = f["id"].as_str().unwrap_or("");
            let law_id = f["src_law"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| f["dst_law"].as_str().filter(|s| !s.is_empty()));
            let art_raw = f["src_art"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| f["dst_art"].as_str().filter(|s| !s.is_empty()));
            let (Some(law_id), Some(art_raw)) = (law_id, art_raw) else {
                continue;
            };
            let art_num = normalize_art_key(art_raw);
            let kind = f["kind"].as_str().unwrap_or("finding");
            let reason = f["reason"].as_str().unwrap_or("");
            let quote = f["quote"].as_str().filter(|s| !s.is_empty());
            let theorems: Vec<LeanTheoremRef> = finding_theorems
                .get(id)
                .map(|names| {
                    names
                        .iter()
                        .map(|n| resolve_theorem_ref(n, &locs))
                        .collect()
                })
                .unwrap_or_default();
            let title = format!("{kind}: {law_id} art. {art_num}");
            let severity = match kind {
                "missingArt" | "repealedArt" | "repealedLaw" => "alta",
                _ => "media",
            };
            stmt.execute(params![
                law_id,
                art_num,
                id,
                "lean_automated",
                kind,
                severity,
                title,
                reason,
                Option::<&str>::None,
                quote,
                serde_json::to_string(&theorems)?,
            ])?;
        }
    }

    // 2. Deep-read legal/logic findings (deep_read.json)
    let dr_path = snapshot_dir.join("deep_read.json");
    if dr_path.exists() {
        let raw: Value = serde_json::from_str(&fs::read_to_string(dr_path)?)?;
        if let Some(items) = raw["findings"].as_array() {
            for f in items {
                let id = f["id"].as_str().unwrap_or("");
                let law_id = f["src_law"].as_str().unwrap_or("");
                let art_raw = f["src_art"].as_str().unwrap_or("");
                if law_id.is_empty() || art_raw.is_empty() {
                    continue;
                }
                let art_num = normalize_art_key(art_raw);
                let mut theorems = Vec::new();
                if let Some(lt) = f["lean_theorem"].as_str() {
                    for part in lt.split('/') {
                        let name = part.trim();
                        if !name.is_empty() {
                            theorems.push(resolve_theorem_ref(name, &locs));
                        }
                    }
                }
                stmt.execute(params![
                    law_id,
                    art_num,
                    id,
                    "deep_read",
                    f["kind"].as_str().unwrap_or("conflict"),
                    f["severity"].as_str().unwrap_or("alta"),
                    f["title"].as_str().unwrap_or(id),
                    f["explanation"].as_str().unwrap_or(""),
                    f["legal_impact"].as_str(),
                    f["quote"].as_str(),
                    serde_json::to_string(&theorems)?,
                ])?;
            }
        }
    }

    // 3. Normative hierarchy cases (hierarchy.json)
    let h_path = snapshot_dir.join("hierarchy.json");
    if h_path.exists() {
        let raw: Value = serde_json::from_str(&fs::read_to_string(h_path)?)?;
        if let Some(cases) = raw["cases"].as_array() {
            for c in cases {
                let id = c["id"].as_str().unwrap_or("");
                let label = c["label"].as_str().unwrap_or(id);
                let detail = c["detail"].as_str().unwrap_or("");
                let rank_reason = c["rank_reason"].as_str();
                let theorems: Vec<LeanTheoremRef> = c["theorems"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str())
                            .map(|n| resolve_theorem_ref(n, &locs))
                            .collect()
                    })
                    .unwrap_or_default();
                let theorems_json = serde_json::to_string(&theorems)?;

                if let Some(live_list) = c["live"].as_array() {
                    for lv in live_list {
                        let Some(law_id) = lv["norm"].as_str() else {
                            continue;
                        };
                        let Some(art_raw) = lv["art"].as_str() else {
                            continue;
                        };
                        let art_num = normalize_art_key(art_raw);
                        stmt.execute(params![
                            law_id,
                            art_num,
                            id,
                            "lean_hierarchy",
                            c["criterion"].as_str().unwrap_or("hierarchy"),
                            "alta",
                            label,
                            detail,
                            rank_reason,
                            Option::<&str>::None,
                            theorems_json,
                        ])?;
                    }
                }
            }
        }
    }

    Ok(())
}
