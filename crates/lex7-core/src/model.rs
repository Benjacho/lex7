use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ArticleStatus {
    InForce,
    Repealed,
    Missing,
    Unverifiable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotMeta {
    pub snapshot_date: String,
    pub source: String,
    pub laws_count: usize,
    pub articles_count: usize,
    pub verbatim_articles_count: usize,
    pub congreso_findings_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormSummary {
    pub id: String,
    pub title: String,
    pub short_name: String,
    pub spij_id: String,
    pub spij_url: String,
    pub status: String,
    pub replaced_by: Option<String>,
    pub max_num: i64,
    pub index_complete: bool,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeanTheoremRef {
    pub name: String,
    pub file: Option<String>,
    pub line: Option<i64>,
    pub github_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArticleFinding {
    pub id: String,
    pub origin: String,
    pub kind: String,
    pub severity: String,
    pub title: String,
    pub summary: String,
    pub impact: Option<String>,
    pub quote: Option<String>,
    pub theorems: Vec<LeanTheoremRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefCheckResult {
    pub status: ArticleStatus,
    pub reason: String,
    pub law_id: String,
    pub law_title: String,
    pub law_status: String,
    pub replaced_by: Option<String>,
    pub article: String,
    pub spij_id: String,
    pub spij_url: String,
    pub max_num: i64,
    pub index_complete: bool,
    pub heading: Option<String>,
    pub text: Option<String>,
    pub findings: Vec<ArticleFinding>,
    pub explanation: String,
    /// `read` when the article was read from SPIJ without leyes-pe's checks; absent when
    /// leyes-pe verified it. `spij_id` and `spij_url` are then the document it was read from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_level: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub law_id: String,
    pub law_title: String,
    pub art_num: String,
    pub status: String,
    pub heading: String,
    pub snippet: String,
    pub spij_url: String,
    pub rank: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitationIssue {
    pub level: String,
    pub kind: String,
    pub title: String,
    pub quote: String,
    pub law_id: Option<String>,
    pub article: Option<String>,
    pub explanation: String,
    pub suggestion: Option<String>,
    pub spij_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifiedCitation {
    pub law_id: String,
    pub article: String,
    pub status: ArticleStatus,
    pub quote: String,
    pub spij_url: String,
    /// The article's own title, so the reader can tell it is the provision the text means.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// When the caller sent a list of citations: `list` if it named this one, `text` if lex7
    /// read it from the text and the list left it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// `read` when the article was read from SPIJ without leyes-pe's checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_level: Option<String>,
}

/// A citation as the caller read it from a text.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitedArticle {
    /// The norm, as a name, an abbreviation or an id: "Código Procesal Penal", "CPP", "DL-957".
    pub law: String,
    /// The article: "283", "431.1", "45-A", "VI del Título Preliminar".
    pub article: String,
    /// The words of the text that carry the citation, copied literally.
    #[serde(default)]
    pub quote: String,
}

/// An article the text mentions that the verifier could not check.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UncheckedMention {
    pub quote: String,
    /// `norm_not_identified`, `norm_ambiguous`, `article_ambiguous`, `norm_not_in_index`,
    /// `norm_without_text`, `norm_not_listed`, `norm_repealed` or `quote_not_in_text`.
    pub reason: String,
    /// The norm as SPIJ lists it, when the index knows it exists but holds no text for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub norm: Option<CatalogNorm>,
    /// For `norm_not_listed`: the last number SPIJ lists in that numbering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_number: Option<i64>,
    /// For `norm_not_listed`: the day the catalog was fetched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<String>,
}

/// A norm as SPIJ lists it, whether or not the index holds its articles.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogNorm {
    pub spij_id: String,
    /// SPIJ's own name for the kind: `LEY`, `DECRETO LEGISLATIVO`, `DECRETO SUPREMO`...
    pub kind: String,
    pub number: String,
    pub title: String,
    pub published: Option<String>,
    pub issuer: String,
    /// The set SPIJ files it under: `vigente`, or `historico` for norms it keeps as no longer
    /// in force. `vigente` alone does not prove a norm is in force.
    pub fund: String,
    /// 0: listed, no text. 3: text indexed and verified.
    pub level: u8,
    /// The norm's id in the article index, when its text is there.
    pub law_id: Option<String>,
    pub spij_url: String,
}

/// The catalog an index was built with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogInfo {
    pub fetched_at: String,
    pub sha256: String,
    pub norms: usize,
}

/// The texts read from SPIJ that an index was built with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextsInfo {
    pub fetched_at: String,
    pub sha256: String,
    /// Articles read from SPIJ without leyes-pe's checks.
    pub articles: usize,
    /// Norms whose whole text is read, not verified.
    pub norms: usize,
    /// Norms of leyes-pe with some articles read from another document.
    pub extended_norms: usize,
}

/// One kind of norm in one of SPIJ's two sets.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KindCoverage {
    pub kind: String,
    pub fund: String,
    /// How many SPIJ said it holds when the catalog was fetched; 0 for kinds it did not walk.
    pub declared_by_spij: usize,
    pub cataloged: usize,
    pub with_text: usize,
}

/// A norm the indexed articles name and the index has no text for.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissingNorm {
    pub kind: String,
    pub number: String,
    pub title: String,
    pub fund: String,
    pub spij_id: Option<String>,
    pub citing_articles: usize,
}

/// Where the norms named inside the indexed articles stand.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CitedCoverage {
    pub norms: usize,
    pub with_text: usize,
    pub listed_without_text: usize,
    /// The catalog holds every kind the number could be filed under, and none has it.
    pub not_listed: usize,
    /// The catalog does not hold every kind the number could be filed under.
    pub unknown: usize,
    pub citing_articles: usize,
    pub citing_articles_with_text: usize,
    pub citing_articles_listed: usize,
    pub citing_articles_unplaced: usize,
    pub top_missing: Vec<MissingNorm>,
}

/// How much of what SPIJ lists the index holds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoverageReport {
    pub catalog: Option<CatalogInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texts: Option<TextsInfo>,
    pub cataloged: usize,
    /// Norms with text: the ones leyes-pe verified plus the ones only read.
    pub with_text: usize,
    pub kinds: Vec<KindCoverage>,
    pub cited: CitedCoverage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyReport {
    pub snapshot: String,
    pub critical_count: usize,
    pub warning_count: usize,
    pub live_citations_count: usize,
    pub unverifiable_count: usize,
    /// Article mentions found in the text: the ones checked plus the ones in `unchecked`.
    #[serde(default)]
    pub mentions_count: usize,
    #[serde(default)]
    pub unchecked_count: usize,
    /// Set whenever zero counts must not be read as a clean text.
    #[serde(default)]
    pub notice: Option<String>,
    pub issues: Vec<CitationIssue>,
    pub verified_citations: Vec<VerifiedCitation>,
    #[serde(default)]
    pub unchecked: Vec<UncheckedMention>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CongressFindingRecord {
    pub id: String,
    pub pls: Vec<String>,
    pub category: String,
    pub severity: String,
    pub title: String,
    pub law_id: Option<String>,
    pub law_art: Option<String>,
    pub law_quote: Option<String>,
    pub explanation: String,
    pub impact: String,
    pub issue_no: Option<i64>,
    pub issue_state: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CongressBillRecord {
    pub id: String,
    pub camara: String,
    pub estado: String,
    pub grupo: String,
    pub autor: String,
    pub stage: String,
    pub fecha: String,
    pub portal: String,
    pub pdf: String,
    pub titulo: String,
    pub findings_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CongressQueryResult {
    pub total_findings: usize,
    pub total_bills: usize,
    pub findings: Vec<CongressFindingRecord>,
    pub bills: Vec<CongressBillRecord>,
}
