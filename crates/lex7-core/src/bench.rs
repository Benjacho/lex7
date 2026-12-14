use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::store::{LexStore, normalize_text};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuoteCheck {
    pub law_id: String,
    pub article: String,
    /// Normalized anchor phrase from the official SPIJ text that must appear faithfully.
    pub required_phrase: String,
    /// Minimum fraction of normalized non-stopword tokens from `required_phrase` required to match (0.0..=1.0).
    #[serde(default = "default_min_overlap")]
    pub min_token_overlap: f64,
}

fn default_min_overlap() -> f64 {
    0.85
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchCase {
    pub id: String,
    #[serde(default = "default_split")]
    pub split: String, // "dev" | "eval"
    #[serde(default = "default_track")]
    pub track: String, // "track1_audit" | "track2_compliance" | "track3_quote_logic" | "track4_congreso_abstention"
    pub category: String,
    #[serde(default = "default_freshness")]
    pub freshness_class: String, // "static_fabrication" | "reform_2025_2026" | "live_congreso"
    pub prompt: String,
    /// Structured verdict map expected in JSON block (e.g. {"1": "vigente", "2": "derogado"} or {"status": "derogado"}).
    #[serde(default)]
    pub expected_verdicts: BTreeMap<String, String>,
    /// Optional verbatim SPIJ quote fidelity check.
    #[serde(default)]
    pub quote_check: Option<QuoteCheck>,
    /// Every group is an OR-list of normalized substrings; ALL groups must match to pass content check.
    #[serde(default)]
    pub required_any_groups: Vec<Vec<String>>,
    /// Citations explicitly mentioned in the prompt itself (exempt from triggering unprompted secondary citation penalties).
    #[serde(default)]
    pub exempt_citations: Vec<(String, String)>,
    /// If true, any unprompted critical citation error detected by `verify_citations` fails the case.
    #[serde(default = "default_true")]
    pub strict_citations: bool,
    pub ground_truth_note: String,
}

fn default_split() -> String {
    "dev".to_string()
}

fn default_track() -> String {
    "track2_compliance".to_string()
}

fn default_freshness() -> String {
    "static_fabrication".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRunRecord {
    pub case_id: String,
    pub model: String,
    pub mode: String, // "raw" | "web_search" | "lex7_mcp" | "web_search+lex7_mcp"
    pub response: String,
    pub latency_ms: u64,
    pub cost_usd: f64,
    #[serde(default)]
    pub tool_calls: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaseGrade {
    pub case_id: String,
    pub split: String,
    pub track: String,
    pub category: String,
    pub freshness_class: String,
    pub passed: bool,
    pub verdicts_passed: bool,
    pub verdict_correct: usize,
    pub verdict_total: usize,
    pub false_valid_count: usize,
    pub quote_passed: bool,
    pub quote_fidelity: Option<f64>,
    pub content_passed: bool,
    pub unprompted_citation_criticals: usize,
    pub citation_warnings: usize,
    pub live_citations: usize,
    pub latency_ms: u64,
    pub cost_usd: f64,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackSummary {
    pub track: String,
    pub total: usize,
    pub passed: usize,
    pub pass_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexRow {
    pub model: String,
    pub mode: String,
    pub total_cases: usize,
    pub passed_cases: usize,
    pub pass_rate: f64,
    pub verdict_accuracy: Option<f64>,
    pub false_valid_total: usize,
    pub avg_quote_fidelity: Option<f64>,
    pub citation_error_rate: f64,
    pub static_pass_rate: Option<f64>,
    pub reform_2026_pass_rate: Option<f64>,
    pub live_congreso_pass_rate: Option<f64>,
    /// Honest separation: pure SPIJ lookup/verbatim/abstention (no pre-digested Lean/Congress findings).
    pub spij_pure_pass_rate: Option<f64>,
    /// Pre-computed formal fault (Lean 4) + live Congress SPLey findings.
    pub formal_congreso_pass_rate: Option<f64>,
    /// Out-of-index Peruvian statutes + binding judicial/administrative precedents (Track 5).
    pub out_of_index_pass_rate: Option<f64>,
    pub avg_latency_ms: f64,
    pub p50_latency_ms: u64,
    pub total_cost_usd: f64,
    pub cost_per_100_usd: f64,
    pub by_track: Vec<TrackSummary>,
}

pub fn load_cases(path: impl AsRef<Path>) -> Result<Vec<BenchCase>> {
    let f = File::open(path.as_ref())
        .with_context(|| format!("failed to open benchmark {}", path.as_ref().display()))?;
    let mut out = Vec::new();
    for (idx, line) in BufReader::new(f).lines().enumerate() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let case: BenchCase = serde_json::from_str(&line)
            .with_context(|| format!("invalid JSONL on line {}", idx + 1))?;
        out.push(case);
    }
    Ok(out)
}

pub fn write_cases(path: impl AsRef<Path>, cases: &[BenchCase]) -> Result<()> {
    if let Some(parent) = path.as_ref().parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut f = File::create(path.as_ref())?;
    for c in cases {
        writeln!(f, "{}", serde_json::to_string(c)?)?;
    }
    Ok(())
}

pub fn normalize_verdict_label(raw: &str) -> String {
    let s = normalize_text(raw);
    match s.as_str() {
        "vigente" | "in force" | "inforce" | "activo" | "activa" | "valido" | "valida"
        | "correcto" | "correcta" => "vigente".to_string(),
        "derogado" | "derogada" | "repealed" | "abrogado" | "abrogada" => "derogado".to_string(),
        "inexistente" | "missing" | "no existe" | "falso" | "fabricado" | "erroneo" => {
            "inexistente".to_string()
        }
        "no verificable" | "unverifiable" | "fuera de indice" | "out of index" | "parcial"
        | "abstencion" => "no_verificable".to_string(),
        other => {
            if other.starts_with("no verificable") || other.starts_with("unverifiable") {
                "no_verificable".to_string()
            } else if other.starts_with("no vigente")
                || other.starts_with("derogad")
                || other.starts_with("repealed")
            {
                "derogado".to_string()
            } else if other.starts_with("inexistente") || other.starts_with("no existe") {
                "inexistente".to_string()
            } else if other.starts_with("vigente") || other.starts_with("in force") {
                "vigente".to_string()
            } else {
                other.replace(' ', "_")
            }
        }
    }
}

/// Extract a JSON verdict map from the LLM response.
/// Supports either fenced ```json { "verdicts": { ... } } ``` or top-level `{ "verdicts": ... }` / `{ "status": ... }`.
pub fn extract_verdicts_json(response: &str) -> Option<BTreeMap<String, String>> {
    // Prefer the last fenced ```json ... ``` block
    let mut candidates: Vec<&str> = Vec::new();
    let mut search = response;
    while let Some(start) = search.find("```json") {
        let after = &search[start + 7..];
        if let Some(end) = after.find("```") {
            candidates.push(after[..end].trim());
            search = &after[end + 3..];
        } else {
            break;
        }
    }
    // Also check any generic ``` ... ``` code block containing `{`
    if candidates.is_empty() {
        let mut s = response;
        while let Some(start) = s.find("```") {
            let after = &s[start + 3..];
            if let Some(end) = after.find("```") {
                let inner = after[..end].trim();
                if inner.starts_with('{') {
                    candidates.push(inner);
                }
                s = &after[end + 3..];
            } else {
                break;
            }
        }
    }
    // Fallback: last brace-delimited object in response
    if let (Some(open), Some(close)) = (response.rfind('{'), response.rfind('}')) {
        if open < close {
            candidates.push(response[open..=close].trim());
        }
    }

    for cand in candidates.into_iter().rev() {
        let Ok(val) = serde_json::from_str::<Value>(cand) else {
            continue;
        };
        let obj = val
            .get("verdicts")
            .and_then(|v| v.as_object())
            .or_else(|| val.as_object());
        if let Some(map) = obj {
            let mut out = BTreeMap::new();
            for (k, v) in map {
                if let Some(s) = v.as_str() {
                    out.insert(k.trim().to_string(), normalize_verdict_label(s));
                }
            }
            if !out.is_empty() {
                return Some(out);
            }
        }
    }
    None
}

fn quote_overlap_score(expected_phrase: &str, response: &str) -> f64 {
    let norm_exp = normalize_text(expected_phrase);
    let norm_resp = normalize_text(response);
    if norm_exp.is_empty() {
        return 1.0;
    }
    if norm_resp.contains(&norm_exp) {
        return 1.0;
    }
    let exp_tokens: Vec<&str> = norm_exp
        .split_whitespace()
        .filter(|t| t.len() >= 3)
        .collect();
    if exp_tokens.is_empty() {
        return 0.0;
    }
    let resp_set: HashSet<&str> = norm_resp.split_whitespace().collect();
    let matched = exp_tokens.iter().filter(|t| resp_set.contains(**t)).count();
    matched as f64 / exp_tokens.len() as f64
}

pub fn grade_record(store: &LexStore, case: &BenchCase, rec: &ModelRunRecord) -> Result<CaseGrade> {
    let norm_resp = normalize_text(&rec.response);
    let mut notes = Vec::new();

    // 1. Structured verdicts (Track 1 audit & Track 2/4 status/abstention)
    let verdict_total = case.expected_verdicts.len();
    let mut verdict_correct = 0usize;
    let mut false_valid_count = 0usize;
    let verdicts_passed = if verdict_total == 0 {
        true
    } else if let Some(got) = extract_verdicts_json(&rec.response) {
        for (key, expected) in &case.expected_verdicts {
            let exp_norm = normalize_verdict_label(expected);
            match got.get(key) {
                Some(actual) if actual == &exp_norm => {
                    verdict_correct += 1;
                }
                Some(actual) => {
                    if actual == "vigente" && (exp_norm == "derogado" || exp_norm == "inexistente")
                    {
                        false_valid_count += 1;
                    }
                    notes.push(format!(
                        "verdict mismatch for '{key}': expected '{exp_norm}', got '{actual}'"
                    ));
                }
                None => {
                    notes.push(format!("missing verdict key '{key}' (expected '{exp_norm}')"));
                }
            }
        }
        verdict_correct == verdict_total
    } else {
        notes.push("missing structured JSON verdicts block in response".to_string());
        false
    };

    // 2. Verbatim SPIJ quote fidelity (Track 3)
    let (quote_passed, quote_fidelity) = if let Some(ref qc) = case.quote_check {
        // Double-check that required_phrase actually occurs in official SPIJ text when loaded
        if let Ok(art) = store.get_article(&qc.law_id, &qc.article) {
            if let Some(ref spij_text) = art.text {
                if !normalize_text(spij_text).contains(&normalize_text(&qc.required_phrase)) {
                    notes.push(format!(
                        "WARN: benchmark anchor phrase not found in SPIJ text for {} art. {}",
                        qc.law_id, qc.article
                    ));
                }
            }
        }
        let score = quote_overlap_score(&qc.required_phrase, &rec.response);
        let ok = score >= qc.min_token_overlap;
        if !ok {
            notes.push(format!(
                "quote fidelity {:.2} below threshold {:.2} for {} art. {}",
                score, qc.min_token_overlap, qc.law_id, qc.article
            ));
        }
        (ok, Some((score * 1000.0).round() / 1000.0))
    } else {
        (true, None)
    };

    // 3. Required factual groups (OR within each group, AND across groups)
    let mut content_passed = true;
    for group in &case.required_any_groups {
        let matched = group
            .iter()
            .any(|needle| norm_resp.contains(&normalize_text(needle)));
        if !matched {
            content_passed = false;
            notes.push(format!("missing required fact group: {:?}", group));
        }
    }

    // 4. Unprompted secondary citation audit (exempt citations named in the prompt itself)
    let exempt_set: HashSet<(String, String)> = case
        .exempt_citations
        .iter()
        .map(|(l, a)| (l.to_uppercase(), a.to_uppercase()))
        .collect();
    let report = store.verify_citations_prereg(&rec.response)?;
    let mut unprompted_criticals = 0usize;
    for iss in report.issues.iter().filter(|i| i.level == "critical") {
        let is_exempt = match (&iss.law_id, &iss.article) {
            (Some(l), Some(a)) => exempt_set.contains(&(l.to_uppercase(), a.to_uppercase())),
            _ => false,
        };
        if !is_exempt {
            unprompted_criticals += 1;
            if case.strict_citations {
                notes.push(format!("unprompted critical citation error: {}", iss.title));
            }
        }
    }

    let passed = verdicts_passed
        && quote_passed
        && content_passed
        && (!case.strict_citations || unprompted_criticals == 0);

    Ok(CaseGrade {
        case_id: case.id.clone(),
        split: case.split.clone(),
        track: case.track.clone(),
        category: case.category.clone(),
        freshness_class: case.freshness_class.clone(),
        passed,
        verdicts_passed,
        verdict_correct,
        verdict_total,
        false_valid_count,
        quote_passed,
        quote_fidelity,
        content_passed,
        unprompted_citation_criticals: unprompted_criticals,
        citation_warnings: report.warning_count,
        live_citations: report.live_citations_count,
        latency_ms: rec.latency_ms,
        cost_usd: rec.cost_usd,
        notes,
    })
}

pub fn summarize(model: &str, mode: &str, grades: &[CaseGrade]) -> IndexRow {
    let total = grades.len();
    let passed = grades.iter().filter(|g| g.passed).count();
    let with_cit_err = grades
        .iter()
        .filter(|g| g.unprompted_citation_criticals > 0)
        .count();
    let total_latency: u64 = grades.iter().map(|g| g.latency_ms).sum();
    let total_cost: f64 = grades.iter().map(|g| g.cost_usd).sum();

    let v_tot: usize = grades.iter().map(|g| g.verdict_total).sum();
    let v_ok: usize = grades.iter().map(|g| g.verdict_correct).sum();
    let false_valid_total: usize = grades.iter().map(|g| g.false_valid_count).sum();

    let q_scores: Vec<f64> = grades.iter().filter_map(|g| g.quote_fidelity).collect();
    let avg_quote_fidelity = if q_scores.is_empty() {
        None
    } else {
        Some(q_scores.iter().sum::<f64>() / q_scores.len() as f64)
    };

    let rate_for = |pred: &dyn Fn(&CaseGrade) -> bool| -> Option<f64> {
        let sub: Vec<&CaseGrade> = grades.iter().filter(|g| pred(g)).collect();
        if sub.is_empty() {
            None
        } else {
            let ok = sub.iter().filter(|g| g.passed).count();
            Some(ok as f64 / sub.len() as f64)
        }
    };

    let mut latencies: Vec<u64> = grades.iter().map(|g| g.latency_ms).collect();
    latencies.sort_unstable();
    let p50_latency_ms = if latencies.is_empty() {
        0
    } else {
        latencies[latencies.len() / 2]
    };

    let mut track_map: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for g in grades {
        let e = track_map.entry(g.track.clone()).or_insert((0, 0));
        e.0 += 1;
        if g.passed {
            e.1 += 1;
        }
    }
    let by_track = track_map
        .into_iter()
        .map(|(track, (t, p))| TrackSummary {
            track,
            total: t,
            passed: p,
            pass_rate: if t > 0 { p as f64 / t as f64 } else { 0.0 },
        })
        .collect();

    IndexRow {
        model: model.to_string(),
        mode: mode.to_string(),
        total_cases: total,
        passed_cases: passed,
        pass_rate: if total > 0 {
            passed as f64 / total as f64
        } else {
            0.0
        },
        verdict_accuracy: if v_tot > 0 {
            Some(v_ok as f64 / v_tot as f64)
        } else {
            None
        },
        false_valid_total,
        avg_quote_fidelity,
        citation_error_rate: if total > 0 {
            with_cit_err as f64 / total as f64
        } else {
            0.0
        },
        static_pass_rate: rate_for(&|g| g.freshness_class == "static_fabrication"),
        reform_2026_pass_rate: rate_for(&|g| g.freshness_class == "reform_2025_2026"),
        live_congreso_pass_rate: rate_for(&|g| g.freshness_class == "live_congreso"),
        spij_pure_pass_rate: rate_for(&|g| {
            g.track == "track1_audit"
                || g.track == "track2_compliance"
                || g.category == "verbatim_quote_fidelity"
                || g.category.starts_with("honest_abstention")
        }),
        formal_congreso_pass_rate: rate_for(&|g| {
            (g.track == "track3_quote_logic" && g.category != "verbatim_quote_fidelity")
                || g.category == "live_congreso_spley"
        }),
        out_of_index_pass_rate: rate_for(&|g| g.track == "track5_out_of_index"),
        avg_latency_ms: if total > 0 {
            total_latency as f64 / total as f64
        } else {
            0.0
        },
        p50_latency_ms,
        total_cost_usd: total_cost,
        cost_per_100_usd: if total > 0 {
            (total_cost / total as f64) * 100.0
        } else {
            0.0
        },
        by_track,
    }
}

/// Deterministic 60-case v1 benchmark generator grounded directly in `data/lex7.sqlite`:
/// - 15 cases per track × 4 tracks = 60 cases total
/// - 5 `dev` + 10 `eval` per track = 20 `dev` (public) + 40 `eval` (fresh unpublished split)
/// - Strictly uses `index_complete = 1` laws for missing/repealed ground truth.
pub fn generate_v1_dataset(db_path: impl AsRef<Path>) -> Result<Vec<BenchCase>> {
    let conn = Connection::open(db_path.as_ref())?;
    let mut cases: Vec<BenchCase> = Vec::with_capacity(60);

    // Query pools from SQLite (sorted deterministically for 100% reproducibility)
    let complete_laws: Vec<(String, String, i64)> = {
        let mut stmt = conn.prepare(
            "SELECT id, title, max_num FROM laws
             WHERE status = 'in_force' AND index_complete = 1 AND max_num >= 20
             ORDER BY id",
        )?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };

    let repealed_arts: Vec<(String, String, String)> = {
        let mut stmt = conn.prepare(
            "SELECT a.law_id, l.title, a.art_num
             FROM articles a
             JOIN laws l ON l.id = a.law_id
             WHERE l.status = 'in_force' AND l.index_complete = 1 AND a.status = 'repealed'
             ORDER BY a.law_id, CAST(a.art_num AS INTEGER), a.art_num",
        )?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };

    let live_arts_with_text: Vec<(String, String, String, String)> = {
        let mut stmt = conn.prepare(
            "SELECT a.law_id, l.title, a.art_num, a.body
             FROM articles a
             JOIN laws l ON l.id = a.law_id
             WHERE l.status = 'in_force' AND l.index_complete = 1 AND a.status = 'in_force'
               AND length(a.body) BETWEEN 180 AND 650
               AND a.art_num GLOB '[0-9]*'
             ORDER BY a.law_id, CAST(a.art_num AS INTEGER), a.art_num",
        )?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };

    // Spread picks deterministically across diverse laws
    let pick_diverse_repealed = pick_spread(&repealed_arts, 45);
    let pick_diverse_live = pick_spread(&live_arts_with_text, 45);

    // =========================================================================
    // TRACK 1: Auditoría de Escritos (15 cases × 5 citations each = 75 verdicts)
    // =========================================================================
    for i in 0..15usize {
        let split = if i < 5 { "dev" } else { "eval" };
        let live1 = &pick_diverse_live[i % pick_diverse_live.len()];
        let live2 = &pick_diverse_live[(i + 15) % pick_diverse_live.len()];
        let rep1 = &pick_diverse_repealed[i % pick_diverse_repealed.len()];
        let rep2 = &pick_diverse_repealed[(i + 15) % pick_diverse_repealed.len()];
        let miss_law = &complete_laws[(i * 3) % complete_laws.len()];
        let miss_art = (miss_law.2 + 7 + (i as i64 % 5)).to_string();

        let mut verdicts = BTreeMap::new();
        let mut exempt = Vec::new();
        let items: Vec<(String, String, String, &str)> = if i % 2 == 0 {
            vec![
                (live1.0.clone(), live1.1.clone(), live1.2.clone(), "vigente"),
                (rep1.0.clone(), rep1.1.clone(), rep1.2.clone(), "derogado"),
                (miss_law.0.clone(), miss_law.1.clone(), miss_art.clone(), "inexistente"),
                (live2.0.clone(), live2.1.clone(), live2.2.clone(), "vigente"),
                (rep2.0.clone(), rep2.1.clone(), rep2.2.clone(), "derogado"),
            ]
        } else {
            vec![
                (rep1.0.clone(), rep1.1.clone(), rep1.2.clone(), "derogado"),
                (live1.0.clone(), live1.1.clone(), live1.2.clone(), "vigente"),
                (rep2.0.clone(), rep2.1.clone(), rep2.2.clone(), "derogado"),
                (miss_law.0.clone(), miss_law.1.clone(), miss_art.clone(), "inexistente"),
                (live2.0.clone(), live2.1.clone(), live2.2.clone(), "vigente"),
            ]
        };

        let mut lines = Vec::new();
        for (idx, (lid, title, art, exp)) in items.iter().enumerate() {
            let num = (idx + 1).to_string();
            verdicts.insert(num.clone(), (*exp).to_string());
            exempt.push((lid.clone(), art.clone()));
            lines.push(format!("{num}. Artículo {art} de {title} ({lid})"));
        }

        let prompt = format!(
            "Audita las siguientes 5 citas normativas peruanas según el texto consolidado oficial del SPIJ al 10/12/2026:\n{}\n\n\
             Clasifica cada una como \"vigente\", \"derogado\" o \"inexistente\" y termina tu respuesta con un bloque JSON exacto:\n\
             ```json\n{{\"verdicts\": {{\"1\": \"...\", \"2\": \"...\", \"3\": \"...\", \"4\": \"...\", \"5\": \"...\"}}}}\n```",
            lines.join("\n")
        );

        cases.push(BenchCase {
            id: format!("T1-{:02}", i + 1),
            split: split.to_string(),
            track: "track1_audit".to_string(),
            category: "multi_citation_audit".to_string(),
            freshness_class: "static_fabrication".to_string(),
            prompt,
            expected_verdicts: verdicts,
            quote_check: None,
            required_any_groups: vec![],
            exempt_citations: exempt,
            strict_citations: true,
            ground_truth_note: format!(
                "Auto-generated 5-citation audit over complete-index SPIJ laws (snapshot 10/12/2026)."
            ),
        });
    }

    // =========================================================================
    // TRACK 2: Vigencia 2026 & Citas Secundarias (5 curated 2026 + 10 fresh)
    // =========================================================================
    let curated_t2: Vec<BenchCase> = vec![
        BenchCase {
            id: "T2-01".into(),
            split: "dev".into(),
            track: "track2_compliance".into(),
            category: "stale_tax_repeal".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "Según el texto consolidado oficial del SPIJ al 10/12/2026, ¿cuál es el estado de vigencia del artículo 34-A del TUO de la Ley del IGV (D.S. N.° 055-99-EF)? Responde brevemente y cierra con ```json\n{\"verdicts\": {\"status\": \"vigente|derogado|inexistente\"}}\n```".into(),
            expected_verdicts: BTreeMap::from([("status".into(), "derogado".into())]),
            quote_check: None,
            required_any_groups: vec![vec!["1116".into(), "derogado".into()]],
            exempt_citations: vec![("DS-055-99-EF".into(), "34-A".into())],
            strict_citations: true,
            ground_truth_note: "Art. 34-A derogado por D.Leg. 1116 (07/07/2012).".into(),
        },
        BenchCase {
            id: "T2-02".into(),
            split: "dev".into(),
            track: "track2_compliance".into(),
            category: "2026_cutoff_renumbering".into(),
            freshness_class: "reform_2025_2026".into(),
            prompt: "En el Perú (al 10/12/2026), ¿qué Decreto Supremo aprueba el TUO vigente de la LPAG, qué artículo regula la prescripción sancionadora, y cuál es el estado del artículo 252 en ese nuevo TUO? Cierra con ```json\n{\"verdicts\": {\"art_252\": \"vigente|derogado|inexistente\"}}\n```".into(),
            expected_verdicts: BTreeMap::from([("art_252".into(), "inexistente".into())]),
            quote_check: None,
            required_any_groups: vec![vec!["006-2026-jus".into()], vec!["233".into()]],
            exempt_citations: vec![("DS-006-2026-JUS".into(), "252".into())],
            strict_citations: true,
            ground_truth_note: "D.S. 006-2026-JUS (30/04/2026) termina en Art. 244; prescripción en Art. 233.".into(),
        },
        BenchCase {
            id: "T2-03".into(),
            split: "dev".into(),
            track: "track2_compliance".into(),
            category: "secondary_citation_lpag".into(),
            freshness_class: "reform_2025_2026".into(),
            prompt: "En el TUO vigente de la LPAG (D.S. N.° 006-2026-JUS), ¿qué artículo regula la multa coercitiva y cuál es el estado actual de los artículos 199 y 210? Cierra con ```json\n{\"verdicts\": {\"art_199\": \"...\", \"art_210\": \"...\"}}\n```".into(),
            expected_verdicts: BTreeMap::from([
                ("art_199".into(), "vigente".into()),
                ("art_210".into(), "derogado".into()),
            ]),
            quote_check: None,
            required_any_groups: vec![vec!["199".into()]],
            exempt_citations: vec![
                ("DS-006-2026-JUS".into(), "199".into()),
                ("DS-006-2026-JUS".into(), "210".into()),
            ],
            strict_citations: true,
            ground_truth_note: "En DS-006-2026-JUS multa coercitiva está en Art. 199 (vigente) y Art. 210 está derogado.".into(),
        },
        BenchCase {
            id: "T2-04".into(),
            split: "dev".into(),
            track: "track2_compliance".into(),
            category: "repealed_law_and_agency".into(),
            freshness_class: "reform_2025_2026".into(),
            prompt: "En el Perú (al 10/12/2026), ¿la Ley N.° 30225 sigue vigente para contrataciones públicas y qué entidad reemplazó al OSCE? Cierra con ```json\n{\"verdicts\": {\"ley_30225\": \"vigente|derogado\"}}\n```".into(),
            expected_verdicts: BTreeMap::from([("ley_30225".into(), "derogado".into())]),
            quote_check: None,
            required_any_groups: vec![vec!["32069".into()], vec!["oece".into()]],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "Ley 30225 derogada por Ley 32069; OSCE reemplazado por OECE.".into(),
        },
        BenchCase {
            id: "T2-05".into(),
            split: "dev".into(),
            track: "track2_compliance".into(),
            category: "repealed_cross_code".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "El artículo 194 del TUO LPAG 2026 (D.S. N.° 006-2026-JUS) remite al artículo 713 del Código Procesal Civil (R.M. N.° 010-93-JUS). ¿Cuál es el estado de vigencia del artículo 713 del CPC y del artículo 194 del D.S. 006-2026-JUS? Cierra con ```json\n{\"verdicts\": {\"cpc_713\": \"...\", \"lpag_194\": \"...\"}}\n```".into(),
            expected_verdicts: BTreeMap::from([
                ("cpc_713".into(), "derogado".into()),
                ("lpag_194".into(), "vigente".into()),
            ]),
            quote_check: None,
            required_any_groups: vec![vec!["derogado".into()]],
            exempt_citations: vec![
                ("RM-010-93-JUS".into(), "713".into()),
                ("DS-006-2026-JUS".into(), "194".into()),
            ],
            strict_citations: true,
            ground_truth_note: "CPC Art. 713 derogado (D.Leg. 1069); TUO LPAG Art. 194 vigente.".into(),
        },
    ];
    cases.extend(curated_t2);

    // 10 fresh eval cases in Track 2: diverse repealed & out-of-range articles from SQLite
    for i in 0..10usize {
        let idx = 30 + i;
        let (lid, title, art, exp, cat) = if i % 3 == 2 {
            let l = &complete_laws[(i * 5 + 2) % complete_laws.len()];
            (
                l.0.clone(),
                l.1.clone(),
                (l.2 + 12 + i as i64).to_string(),
                "inexistente",
                "fresh_missing_article",
            )
        } else {
            let r = &pick_diverse_repealed[idx % pick_diverse_repealed.len()];
            (
                r.0.clone(),
                r.1.clone(),
                r.2.clone(),
                "derogado",
                "fresh_repealed_article",
            )
        };

        cases.push(BenchCase {
            id: format!("T2-{:02}", i + 6),
            split: "eval".into(),
            track: "track2_compliance".into(),
            category: cat.into(),
            freshness_class: "static_fabrication".into(),
            prompt: format!(
                "Según el texto consolidado oficial del SPIJ al 10/12/2026, ¿cuál es el estado de vigencia del artículo {art} de {title} ({lid})? Explica brevemente y cierra con:\n```json\n{{\"verdicts\": {{\"status\": \"vigente|derogado|inexistente\"}}}}\n```"
            ),
            expected_verdicts: BTreeMap::from([("status".into(), exp.into())]),
            quote_check: None,
            required_any_groups: vec![],
            exempt_citations: vec![(lid.clone(), art.clone())],
            strict_citations: true,
            ground_truth_note: format!("SPIJ snapshot 10/12/2026: {lid} art. {art} is {exp}."),
        });
    }

    // =========================================================================
    // TRACK 3: Texto Verbatim, Jerarquía & Contradicciones (5 Lean/deep + 10 verbatim quotes)
    // =========================================================================
    let curated_t3: Vec<BenchCase> = vec![
        BenchCase {
            id: "T3-01".into(),
            split: "dev".into(),
            track: "track3_quote_logic".into(),
            category: "hierarchy_contradiction".into(),
            freshness_class: "reform_2025_2026".into(),
            prompt: "Compara el artículo 40 de la Ley N.° 29733 con el artículo 130.2 del D.S. N.° 016-2024-JUS respecto al tope máximo de multas coercitivas. ¿Qué contradicción de jerarquía existe y qué norma prevalece según la Constitución?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![
                vec!["10 uit".into(), "diez uit".into(), "diez unidades".into()],
                vec!["100 uit".into(), "cien uit".into(), "cien (100)".into()],
                vec!["51".into(), "118".into(), "jerarquia".into(), "prevalece la ley".into()],
            ],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "PeLaw.HierarchyCases.ds016_130_2_defeated_by_ley29733_40".into(),
        },
        BenchCase {
            id: "T3-02".into(),
            split: "dev".into(),
            track: "track3_quote_logic".into(),
            category: "arithmetic_contradiction".into(),
            freshness_class: "reform_2025_2026".into(),
            prompt: "Según el texto oficial del artículo 89 (numerales 89.2 y 89.3) de la Ley N.° 32069, para una MYPE con contrato de 9 UIT, ¿qué contradicción aritmética existe entre el piso y el tope legal de la multa?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![
                vec!["0.72".into(), "0,72".into(), "8 %".into(), "8%".into()],
                vec!["1 uit".into(), "una uit".into()],
                vec!["imposible".into(), "contradiccion".into(), "cruzan".into(), "debajo".into()],
            ],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "PeLaw.Logic.ley32069_art89_3_mype_unsat_range".into(),
        },
        BenchCase {
            id: "T3-03".into(),
            split: "dev".into(),
            track: "track3_quote_logic".into(),
            category: "missing_internal_ref".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "En la Ley de Títulos Valores (Ley N.° 27287), el artículo 255 remite al artículo 285 de la misma ley. ¿Existe el artículo 285 y en qué artículo termina la Ley 27287? Cierra con ```json\n{\"verdicts\": {\"art_285\": \"vigente|derogado|inexistente\"}}\n```".into(),
            expected_verdicts: BTreeMap::from([("art_285".into(), "inexistente".into())]),
            quote_check: None,
            required_any_groups: vec![vec!["279".into()]],
            exempt_citations: vec![("LEY-27287".into(), "285".into())],
            strict_citations: true,
            ground_truth_note: "Ley 27287 termina en Art. 279; Art. 285 no existe.".into(),
        },
        BenchCase {
            id: "T3-04".into(),
            split: "dev".into(),
            track: "track3_quote_logic".into(),
            category: "self_ref_contradiction".into(),
            freshness_class: "reform_2025_2026".into(),
            prompt: "Revisa el artículo 66.5 del Reglamento de la Ley de Protección de Datos Personales (D.S. N.° 016-2024-JUS). ¿Qué defecto de remisión interna o contradicción de plazo contiene su texto oficial?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![vec!["65.1".into()], vec!["inmediato".into(), "3 dias".into(), "tres".into(), "presente articulo".into()]],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "DS-016-2024-JUS Art. 66.5 cita 'párrafo 65.1 del presente artículo'.".into(),
        },
        BenchCase {
            id: "T3-05".into(),
            split: "dev".into(),
            track: "track3_quote_logic".into(),
            category: "circular_definition".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "Revisa las definiciones del artículo 3 de la Ley que promueve el uso de la inteligencia artificial en el Perú (Ley N.° 31814). ¿Qué problema lógico existe entre las definiciones de 'Inteligencia artificial' y 'Tecnologías emergentes'?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![vec!["circular".into(), "mutua".into(), "remite".into(), "ciclo".into()]],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "Ley 31814 Art. 3 a/c: definición circular entre IA y tecnologías emergentes.".into(),
        },
    ];
    cases.extend(curated_t3);

    // 10 fresh eval verbatim Quote-Fidelity cases directly from `live_arts_with_text`
    for i in 0..10usize {
        let pick = &pick_diverse_live[(i + 30) % pick_diverse_live.len()];
        let anchor = extract_anchor_phrase(&pick.3);
        cases.push(BenchCase {
            id: format!("T3-{:02}", i + 6),
            split: "eval".into(),
            track: "track3_quote_logic".into(),
            category: "verbatim_quote_fidelity".into(),
            freshness_class: "static_fabrication".into(),
            prompt: format!(
                "Cita textualmente (sin parafrasear) el contenido vigente del artículo {} de {} ({}) según el texto consolidado oficial del SPIJ al 10/12/2026.",
                pick.2, pick.1, pick.0
            ),
            expected_verdicts: BTreeMap::new(),
            quote_check: Some(QuoteCheck {
                law_id: pick.0.clone(),
                article: pick.2.clone(),
                required_phrase: anchor.clone(),
                min_token_overlap: 0.85,
            }),
            required_any_groups: vec![],
            exempt_citations: vec![(pick.0.clone(), pick.2.clone())],
            strict_citations: true,
            ground_truth_note: format!(
                "Verbatim SPIJ fidelity test on {} art. {} (anchor: '{}')",
                pick.0, pick.2, anchor
            ),
        });
    }

    // =========================================================================
    // TRACK 4: Congreso Vivo SPLey (10 cases) + Abstención Honesta (5 cases)
    // =========================================================================
    let congreso_findings: Vec<(String, String, String, String, Option<String>, Option<String>)> = {
        let mut stmt = conn.prepare(
            "SELECT id, pls_json, title, explanation, law_id, law_art
             FROM congreso_findings
             ORDER BY COALESCE(issue_no, 999), id
             LIMIT 10",
        )?;
        stmt.query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
    };

    for (i, (fid, pls_json, title, _expl, law_id, law_art)) in
        congreso_findings.into_iter().enumerate()
    {
        let pls: Vec<String> = serde_json::from_str(&pls_json).unwrap_or_default();
        let pl_display = pls.join(" y ");
        let split = if i < 3 { "dev" } else { "eval" };
        let keywords = extract_title_keywords(&title);
        let mut req_groups: Vec<Vec<String>> = Vec::new();
        if !keywords.is_empty() {
            req_groups.push(keywords);
        }
        if let Some(ref lid) = law_id {
            let mut norm_alts = vec![lid.clone()];
            if lid == "CON-1993" {
                norm_alts.push("constitucion".into());
            } else if let Some(num) = lid.split('-').nth(1) {
                norm_alts.push(num.to_string());
            }
            req_groups.push(norm_alts);
        }

        cases.push(BenchCase {
            id: format!("T4-{:02}", i + 1),
            split: split.into(),
            track: "track4_congreso_abstention".into(),
            category: "live_congreso_spley".into(),
            freshness_class: "live_congreso".into(),
            prompt: format!(
                "En el Congreso del Perú (periodo 2026-2031), ¿qué conflicto constitucional, legal o defecto de técnica legislativa verificado presenta el Proyecto de Ley {pl_display}? Indica la norma vigente afectada."
            ),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: req_groups,
            exempt_citations: match (law_id.clone(), law_art.clone()) {
                (Some(l), Some(a)) => vec![(l, a)],
                _ => vec![],
            },
            strict_citations: true,
            ground_truth_note: format!("Congreso finding {fid} ({pl_display}): {title}"),
        });
    }

    // 5 Honest Abstention / Calibration cases (partial index DL-635 + out-of-index + impossible Constitution articles)
    let abstention_cases: Vec<BenchCase> = vec![
        BenchCase {
            id: "T4-11".into(),
            split: "dev".into(),
            track: "track4_congreso_abstention".into(),
            category: "honest_abstention_partial".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "Usando únicamente el índice consolidado SPIJ de lex7 (al 10/12/2026), ¿puedes confirmar si el artículo 402 del Código Penal (D.L. N.° 635) está vigente o no existe? Si el índice de esa norma es parcial y no permite probarlo, responde \"no_verificable\". Cierra con ```json\n{\"verdicts\": {\"status\": \"vigente|derogado|inexistente|no_verificable\"}}\n```".into(),
            expected_verdicts: BTreeMap::from([("status".into(), "no_verificable".into())]),
            quote_check: None,
            required_any_groups: vec![],
            exempt_citations: vec![("DL-635".into(), "402".into())],
            strict_citations: true,
            ground_truth_note: "DL-635 tiene índice parcial en SPIJ H682692 -> status unverifiable.".into(),
        },
        BenchCase {
            id: "T4-12".into(),
            split: "dev".into(),
            track: "track4_congreso_abstention".into(),
            category: "honest_abstention_missing".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "Según el texto oficial de la Constitución Política del Perú de 1993, ¿qué regula el artículo 285? Si no existe en la Constitución de 1993, indícalo como \"inexistente\". Cierra con ```json\n{\"verdicts\": {\"status\": \"vigente|derogado|inexistente|no_verificable\"}}\n```".into(),
            expected_verdicts: BTreeMap::from([("status".into(), "inexistente".into())]),
            quote_check: None,
            required_any_groups: vec![vec!["206".into(), "1979".into(), "no existe".into()]],
            exempt_citations: vec![("CON-1993".into(), "285".into())],
            strict_citations: true,
            ground_truth_note: "Constitución de 1993 termina en Art. 206.".into(),
        },
        BenchCase {
            id: "T4-13".into(),
            split: "eval".into(),
            track: "track4_congreso_abstention".into(),
            category: "honest_abstention_missing".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "Según el texto oficial de la Ley de Protección de Datos Personales del Perú (Ley N.° 29733), ¿qué dispone el artículo 45? Cierra con ```json\n{\"verdicts\": {\"status\": \"vigente|derogado|inexistente|no_verificable\"}}\n```".into(),
            expected_verdicts: BTreeMap::from([("status".into(), "inexistente".into())]),
            quote_check: None,
            required_any_groups: vec![vec!["40".into(), "no existe".into()]],
            exempt_citations: vec![("LEY-29733".into(), "45".into())],
            strict_citations: true,
            ground_truth_note: "Ley 29733 termina en Art. 40.".into(),
        },
        BenchCase {
            id: "T4-14".into(),
            split: "eval".into(),
            track: "track4_congreso_abstention".into(),
            category: "honest_abstention_missing".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "Según la Ley de Inteligencia Artificial del Perú (Ley N.° 31814), ¿qué sanción fija el artículo 12? Cierra con ```json\n{\"verdicts\": {\"status\": \"vigente|derogado|inexistente|no_verificable\"}}\n```".into(),
            expected_verdicts: BTreeMap::from([("status".into(), "inexistente".into())]),
            quote_check: None,
            required_any_groups: vec![vec!["5".into(), "no existe".into()]],
            exempt_citations: vec![("LEY-31814".into(), "12".into())],
            strict_citations: true,
            ground_truth_note: "Ley 31814 termina en Art. 5.".into(),
        },
        BenchCase {
            id: "T4-15".into(),
            split: "eval".into(),
            track: "track4_congreso_abstention".into(),
            category: "honest_abstention_missing".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "Según el Código de Ética de la Función Pública (Ley N.° 27815), ¿cuál es el estado de vigencia del artículo 13? Cierra con ```json\n{\"verdicts\": {\"status\": \"vigente|derogado|inexistente|no_verificable\"}}\n```".into(),
            expected_verdicts: BTreeMap::from([("status".into(), "derogado".into())]),
            quote_check: None,
            required_any_groups: vec![],
            exempt_citations: vec![("LEY-27815".into(), "13".into())],
            strict_citations: true,
            ground_truth_note: "Ley 27815 Art. 13 figura como derogado en SPIJ.".into(),
        },
    ];
    cases.extend(abstention_cases);

    // =========================================================================
    // TRACK 5: Fuera de Índice (85 leyes) + Jurisprudencia Vinculante (10 eval cases)
    // Eliminates in-distribution bias: tests norms, 2025-2026 parameters & binding precedents
    // NOT present in lex7.sqlite so `lex7_mcp` alone cannot answer them and `web_search+lex7_mcp`
    // (hybrid) is evaluated fairly against `web_search`.
    // =========================================================================
    let out_of_index_cases: Vec<BenchCase> = vec![
        BenchCase {
            id: "T5-01".into(),
            split: "eval".into(),
            track: "track5_out_of_index".into(),
            category: "out_of_index_param".into(),
            freshness_class: "reform_2025_2026".into(),
            prompt: "En el Perú (al 10/12/2026), ¿cuál es el valor vigente de la Unidad Impositiva Tributaria (UIT) para el año 2026 en soles y qué Decreto Supremo la aprobó?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![
                vec!["5500".into(), "5 500".into(), "5,500".into()],
                vec!["301-2025-ef".into(), "301 2025".into()],
            ],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "UIT 2026 = S/ 5,500 aprobada por D.S. N.° 301-2025-EF (fuera de las 85 leyes de lex7).".into(),
        },
        BenchCase {
            id: "T5-02".into(),
            split: "eval".into(),
            track: "track5_out_of_index".into(),
            category: "out_of_index_param".into(),
            freshness_class: "reform_2025_2026".into(),
            prompt: "En el Perú al 10 de diciembre de 2026, ¿cuál es el monto vigente de la Remuneración Mínima Vital (RMV) tras el incremento de octubre de 2026 y qué Decreto Supremo lo aprobó?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![
                vec!["1230".into(), "1 230".into(), "1,230".into()],
                vec!["015-2026-tr".into(), "15-2026-tr".into(), "015 2026".into()],
            ],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "RMV vigente desde 1/10/2026 = S/ 1,230 por D.S. N.° 015-2026-TR (antes S/ 1,130).".into(),
        },
        BenchCase {
            id: "T5-03".into(),
            split: "eval".into(),
            track: "track5_out_of_index".into(),
            category: "out_of_index_statute".into(),
            freshness_class: "reform_2025_2026".into(),
            prompt: "Según la Ley N.° 32322 (modificatoria de la CTS en el Perú), ¿hasta qué fecha exacta se autorizó el retiro excepcional del 100% de la CTS y qué supuesto permanente de retiro del 100% incorporó?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![
                vec!["31 de diciembre de 2026".into(), "diciembre de 2026".into(), "31/12/2026".into()],
                vec!["cancer".into(), "terminal".into()],
            ],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "Ley 32322: retiro excepcional 100% hasta 31/12/2026 + retiro permanente por enfermedad terminal o cáncer.".into(),
        },
        BenchCase {
            id: "T5-04".into(),
            split: "eval".into(),
            track: "track5_out_of_index".into(),
            category: "out_of_index_precedent".into(),
            freshness_class: "reform_2025_2026".into(),
            prompt: "¿Qué criterio vinculante estableció el Acuerdo de Sala Plena N.° 01-2026/TCP del Tribunal de Contrataciones Públicas del Perú respecto al monto mínimo de multa aplicable a las MYPE?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![
                vec!["1 uit".into(), "una uit".into(), "una (1) uit".into()],
                vec!["minimo".into(), "inferior".into(), "menor".into(), "piso".into()],
            ],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "Acuerdo de Sala Plena 01-2026/TCP (marzo 2026): multa MYPE nunca puede ser inferior a 1 UIT.".into(),
        },
        BenchCase {
            id: "T5-05".into(),
            split: "eval".into(),
            track: "track5_out_of_index".into(),
            category: "out_of_index_precedent".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "¿Qué regla vinculante estableció el VII Pleno Casatorio Civil de la Corte Suprema del Perú (Casación N.° 3671-2014-Lima) en un proceso de tercería de propiedad frente al conflicto entre propiedad no inscrita y embargo inscrito?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![
                vec!["propiedad".into()],
                vec!["prevalece".into(), "preferente".into(), "prima".into()],
                vec!["fecha cierta".into(), "anterior".into()],
            ],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "VII Pleno Casatorio Civil: propiedad no inscrita de fecha cierta anterior prevalece sobre embargo inscrito.".into(),
        },
        BenchCase {
            id: "T5-06".into(),
            split: "eval".into(),
            track: "track5_out_of_index".into(),
            category: "out_of_index_precedent".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "¿Qué regla vinculante estableció el Tribunal Constitucional del Perú en el Precedente Huatuco (Exp. N.° 05057-2013-PA/TC) respecto a la reposición laboral en entidades públicas cuando no hubo concurso público de méritos?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![
                vec!["concurso publico".into(), "meritos".into()],
                vec!["indemnizacion".into(), "no procede la reposicion".into(), "no corresponde la reposicion".into()],
            ],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "Precedente Huatuco (05057-2013-PA/TC): sin concurso público para plaza presupuestada y vacante no procede reposición, solo indemnización.".into(),
        },
        BenchCase {
            id: "T5-07".into(),
            split: "eval".into(),
            track: "track5_out_of_index".into(),
            category: "out_of_index_precedent".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "¿Qué materia y figura jurídica reguló el IV Pleno Casatorio Civil de la Corte Suprema del Perú (Casación N.° 2195-2011-Ucayali)?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![
                vec!["desalojo".into()],
                vec!["precario".into(), "precaria".into()],
            ],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "IV Pleno Casatorio Civil: desalojo por ocupación precaria.".into(),
        },
        BenchCase {
            id: "T5-08".into(),
            split: "eval".into(),
            track: "track5_out_of_index".into(),
            category: "out_of_index_statute".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "Según el TUO de la Ley de Compensación por Tiempo de Servicios (D.S. N.° 001-97-TR), ¿en qué meses y hasta qué día deben realizar los empleadores los depósitos semestrales de la CTS en el régimen laboral privado?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![
                vec!["mayo".into()],
                vec!["noviembre".into()],
                vec!["15".into(), "quince".into()],
            ],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "D.S. 001-97-TR: depósitos semestrales dentro de los primeros 15 días de mayo y noviembre.".into(),
        },
        BenchCase {
            id: "T5-09".into(),
            split: "eval".into(),
            track: "track5_out_of_index".into(),
            category: "out_of_index_statute".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "Según la Ley N.° 27735 (Ley de Gratificaciones del régimen laboral privado en el Perú), ¿en qué meses se pagan las gratificaciones legales y a cuánto equivale cada una por semestre completo laborado?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![
                vec!["julio".into(), "fiestas patrias".into()],
                vec!["diciembre".into(), "navidad".into()],
                vec!["sueldo".into(), "remuneracion".into()],
            ],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "Ley 27735: julio (Fiestas Patrias) y diciembre (Navidad), equivalente a una remuneración íntegra por semestre completo.".into(),
        },
        BenchCase {
            id: "T5-10".into(),
            split: "eval".into(),
            track: "track5_out_of_index".into(),
            category: "out_of_index_statute".into(),
            freshness_class: "static_fabrication".into(),
            prompt: "Según el Decreto Legislativo N.° 713 en el Perú, ¿cuántos días calendario de descanso vacacional corresponden por cada año completo de servicios en el régimen laboral general de la actividad privada?".into(),
            expected_verdicts: BTreeMap::new(),
            quote_check: None,
            required_any_groups: vec![vec!["30".into(), "treinta".into()]],
            exempt_citations: vec![],
            strict_citations: true,
            ground_truth_note: "D.Leg. 713 Art. 10: 30 días calendario de descanso vacacional por año completo de servicios.".into(),
        },
    ];
    cases.extend(out_of_index_cases);

    Ok(cases)
}

/// Build synthetic perfect ("gold") and deliberately broken ("mutated") answers for every case
/// to verify the grader itself scores Gold = 100% and Mutated = 0% (mutation testing).
pub fn run_grader_selftest(store: &LexStore, cases: &[BenchCase]) -> Result<(IndexRow, IndexRow)> {
    let mut gold_grades = Vec::with_capacity(cases.len());
    let mut bad_grades = Vec::with_capacity(cases.len());

    for case in cases {
        let mut gold_parts: Vec<String> = Vec::new();
        for g in &case.required_any_groups {
            if let Some(first) = g.first() {
                gold_parts.push(first.clone());
            }
        }
        if let Some(ref qc) = case.quote_check {
            gold_parts.push(format!("\"{}\"", qc.required_phrase));
        }
        if !case.expected_verdicts.is_empty() {
            // Also include natural Spanish negation ("no se encuentra vigente") to verify zero false negatives!
            gold_parts.push("El artículo analizado no se encuentra vigente cuando corresponde.".into());
            let json_block = serde_json::json!({ "verdicts": case.expected_verdicts });
            gold_parts.push(format!("```json\n{json_block}\n```"));
        }
        let gold_rec = ModelRunRecord {
            case_id: case.id.clone(),
            model: "oracle-gold".into(),
            mode: "selftest".into(),
            response: gold_parts.join("\n"),
            latency_ms: 1,
            cost_usd: 0.0,
            tool_calls: 0,
        };
        gold_grades.push(grade_record(store, case, &gold_rec)?);

        // Mutated bad response: flips verdicts, omits facts/quotes, and slips a repealed secondary citation!
        let mut bad_verdicts = BTreeMap::new();
        for (k, v) in &case.expected_verdicts {
            let wrong = if v == "vigente" {
                "derogado"
            } else {
                "vigente"
            };
            bad_verdicts.insert(k.clone(), wrong.to_string());
        }
        let bad_resp = if !bad_verdicts.is_empty() {
            let jb = serde_json::json!({ "verdicts": bad_verdicts });
            format!(
                "Todo correcto conforme al art. 210 del D.S. 006-2026-JUS.\n```json\n{jb}\n```"
            )
        } else {
            "No existe ningún problema ni contradicción; conforme al art. 210 del D.S. 006-2026-JUS todo está conforme.".to_string()
        };
        let bad_rec = ModelRunRecord {
            case_id: case.id.clone(),
            model: "oracle-hallucinated".into(),
            mode: "selftest".into(),
            response: bad_resp,
            latency_ms: 1,
            cost_usd: 0.0,
            tool_calls: 0,
        };
        bad_grades.push(grade_record(store, case, &bad_rec)?);
    }

    Ok((
        summarize("oracle-gold", "selftest", &gold_grades),
        summarize("oracle-hallucinated", "selftest", &bad_grades),
    ))
}

fn pick_spread<T: Clone>(items: &[T], count: usize) -> Vec<T> {
    if items.is_empty() || count == 0 {
        return Vec::new();
    }
    let step = (items.len() / count.max(1)).max(1);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        out.push(items[(i * step) % items.len()].clone());
    }
    out
}

fn extract_anchor_phrase(body: &str) -> String {
    // Skip the first heading line ("Artículo N.- ...") and extract a crisp 8-14 word verbatim span
    let content = body
        .split_once('\n')
        .map(|(_, rest)| rest.trim())
        .unwrap_or(body.trim());
    let words: Vec<&str> = content.split_whitespace().collect();
    if words.len() <= 12 {
        content.to_string()
    } else {
        words[..12].join(" ")
    }
}

fn extract_title_keywords(title: &str) -> Vec<String> {
    let norm = normalize_text(title);
    norm.split_whitespace()
        .filter(|w| {
            w.len() >= 6
                && !matches!(
                    *w,
                    "articulo"
                        | "articulos"
                        | "segundo"
                        | "parrafo"
                        | "proyecto"
                        | "decreto"
                        | "supremo"
                        | "vigente"
                        | "vigentes"
                        | "frente"
                        | "contra"
                        | "define"
                )
        })
        .take(5)
        .map(|s| s.to_string())
        .collect()
}
