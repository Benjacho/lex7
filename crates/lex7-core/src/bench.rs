use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::store::{LexStore, normalize_text};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchCase {
    pub id: String,
    pub category: String,
    pub prompt: String,
    /// Every group is an OR-list of normalized substrings; ALL groups must match to pass content check.
    #[serde(default)]
    pub required_any_groups: Vec<Vec<String>>,
    /// Any of these normalized substrings causes an automatic fail (e.g. claiming a repealed article is in force).
    #[serde(default)]
    pub forbidden_substrings: Vec<String>,
    /// If true, any critical citation error detected by `verify_citations` fails the case.
    #[serde(default = "default_true")]
    pub strict_citations: bool,
    pub ground_truth_note: String,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRunRecord {
    pub case_id: String,
    pub model: String,
    pub mode: String, // "raw" | "web_search" | "lex7_mcp"
    pub response: String,
    pub latency_ms: u64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaseGrade {
    pub case_id: String,
    pub category: String,
    pub passed: bool,
    pub content_passed: bool,
    pub forbidden_triggered: Vec<String>,
    pub citation_criticals: usize,
    pub citation_warnings: usize,
    pub live_citations: usize,
    pub latency_ms: u64,
    pub cost_usd: f64,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexRow {
    pub model: String,
    pub mode: String,
    pub total_cases: usize,
    pub passed_cases: usize,
    pub pass_rate: f64,
    pub citation_error_rate: f64,
    pub avg_latency_ms: f64,
    pub total_cost_usd: f64,
    pub cost_per_100_usd: f64,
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

pub fn grade_record(store: &LexStore, case: &BenchCase, rec: &ModelRunRecord) -> Result<CaseGrade> {
    let norm_resp = normalize_text(&rec.response);
    let mut notes = Vec::new();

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

    let mut forbidden_triggered = Vec::new();
    for bad in &case.forbidden_substrings {
        if norm_resp.contains(&normalize_text(bad)) {
            forbidden_triggered.push(bad.clone());
            notes.push(format!("triggered forbidden claim: '{bad}'"));
        }
    }

    let report = store.verify_citations(&rec.response)?;
    if case.strict_citations && report.critical_count > 0 {
        for iss in report.issues.iter().filter(|i| i.level == "critical") {
            notes.push(format!("critical citation error: {}", iss.title));
        }
    }

    let passed = content_passed
        && forbidden_triggered.is_empty()
        && (!case.strict_citations || report.critical_count == 0);

    Ok(CaseGrade {
        case_id: case.id.clone(),
        category: case.category.clone(),
        passed,
        content_passed,
        forbidden_triggered,
        citation_criticals: report.critical_count,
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
    let with_cit_err = grades.iter().filter(|g| g.citation_criticals > 0).count();
    let total_latency: u64 = grades.iter().map(|g| g.latency_ms).sum();
    let total_cost: f64 = grades.iter().map(|g| g.cost_usd).sum();

    let pass_rate = if total > 0 {
        passed as f64 / total as f64
    } else {
        0.0
    };
    let citation_error_rate = if total > 0 {
        with_cit_err as f64 / total as f64
    } else {
        0.0
    };
    let avg_latency_ms = if total > 0 {
        total_latency as f64 / total as f64
    } else {
        0.0
    };
    let cost_per_100_usd = if total > 0 {
        (total_cost / total as f64) * 100.0
    } else {
        0.0
    };

    IndexRow {
        model: model.to_string(),
        mode: mode.to_string(),
        total_cases: total,
        passed_cases: passed,
        pass_rate,
        citation_error_rate,
        avg_latency_ms,
        total_cost_usd: total_cost,
        cost_per_100_usd,
    }
}
