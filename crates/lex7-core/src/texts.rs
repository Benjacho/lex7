//! Text read from SPIJ for norms leyes-pe does not hold, and for the parts of its norms that
//! SPIJ keeps in another document.
//!
//! `scripts/spij-texts.py` writes it with the leyes-pe reader. Nothing else of leyes-pe ran on
//! these articles, so the index records which ones they are: an answer built on one says its
//! text was read, not verified, and links the document it came from.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use rusqlite::{Transaction, params};
use serde_json::{Value, json};

use crate::store::{LexStore, SPIJ_BASE, normalize_art_key};

/// What an answer carries in `text_level` when its article is one of these.
pub const TEXT_LEVEL_READ: &str = "read";

/// An article of the texts, as the index records it.
pub(crate) struct ReadArticle {
    pub law_id: String,
    pub art_num: String,
    pub spij_id: String,
}

/// A norm the texts add or extend.
pub(crate) struct ReadNorm {
    pub law_id: String,
    pub extends: bool,
    pub why: String,
}

#[derive(Default)]
pub(crate) struct AppliedTexts {
    pub norms: Vec<ReadNorm>,
    pub articles: Vec<ReadArticle>,
    pub fetched_at: String,
    pub sha256: String,
}

/// An article as `spij-texts.jsonl` holds it.
struct TextRow {
    art_num: String,
    is_repealed: bool,
    heading: String,
    text: String,
    spij_id: String,
}

/// Which articles of a norm a document stands for: the listed ones, or a range of numbers.
struct Selector {
    listed: Option<HashSet<String>>,
    from: i64,
    to: i64,
}

impl Selector {
    fn of(document: &Value) -> Self {
        Self {
            listed: document["articles"].as_array().map(|nums| {
                nums.iter()
                    .filter_map(|num| num.as_str().map(normalize_art_key))
                    .collect()
            }),
            from: document["from"].as_i64().unwrap_or(1),
            to: document["to"].as_i64().unwrap_or(i64::MAX),
        }
    }

    fn takes(&self, art_num: &str) -> bool {
        match &self.listed {
            Some(listed) => listed.contains(art_num),
            None => leading_number(art_num).is_some_and(|n| self.from <= n && n <= self.to),
        }
    }
}

fn leading_number(art_num: &str) -> Option<i64> {
    let digits: String = art_num.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Merge the texts in `dir` into the laws of the leyes-pe snapshot before they are indexed.
///
/// A new norm becomes one more law. A norm that extends one of leyes-pe replaces the articles
/// its documents stand for and leaves the rest alone.
pub(crate) fn apply(
    dir: &Path,
    lint: &mut Value,
    verbatim: &mut HashMap<(String, String), (String, String)>,
) -> Result<AppliedTexts> {
    let manifest_path = dir.join("spij-texts.manifest.json");
    let manifest: Value = serde_json::from_str(
        &fs::read_to_string(&manifest_path)
            .with_context(|| format!("missing {}", manifest_path.display()))?,
    )?;
    let rows_path = dir.join("spij-texts.jsonl");
    let rows =
        File::open(&rows_path).with_context(|| format!("missing {}", rows_path.display()))?;

    // law id -> (article, status, heading, text, document)
    let mut by_law: HashMap<String, Vec<TextRow>> = HashMap::new();
    let mut total = 0usize;
    for line in BufReader::new(rows).lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let row: Value = serde_json::from_str(&line)?;
        let field = |name: &str| row[name].as_str().unwrap_or("").to_string();
        let art_num = normalize_art_key(&field("art"));
        if field("law_id").is_empty() || art_num.is_empty() {
            bail!(
                "{}: an article without a norm or a number",
                rows_path.display()
            );
        }
        by_law.entry(field("law_id")).or_default().push(TextRow {
            art_num,
            is_repealed: field("status") == "repealed",
            heading: field("heading"),
            text: field("text"),
            spij_id: field("spij_id"),
        });
        total += 1;
    }
    let declared = manifest["articles"].as_u64().unwrap_or(0) as usize;
    if declared != total {
        bail!("the texts manifest declares {declared} articles, the file holds {total}");
    }

    let laws = lint["laws"]
        .as_array_mut()
        .ok_or_else(|| anyhow!("the leyes-pe snapshot lists no laws"))?;
    let mut applied = AppliedTexts {
        fetched_at: manifest["fetched_at"].as_str().unwrap_or("").to_string(),
        sha256: manifest["articles_sha256"]
            .as_str()
            .unwrap_or("")
            .to_string(),
        ..AppliedTexts::default()
    };

    for norm in manifest["norms"].as_array().into_iter().flatten() {
        let id = norm["id"].as_str().unwrap_or("").to_string();
        let articles = by_law.remove(&id).unwrap_or_default();
        if id.is_empty() || articles.is_empty() {
            bail!("the texts manifest names a norm with no articles: '{id}'");
        }
        let extends = norm["extends"].as_bool().unwrap_or(false);
        let position = laws.iter().position(|law| law["id"].as_str() == Some(&id));

        let selectors: Vec<Selector> = norm["documents"]
            .as_array()
            .into_iter()
            .flatten()
            .map(Selector::of)
            .collect();
        let replaced = |num: &str| selectors.iter().any(|s| s.takes(num));

        let mut live: Vec<String> = Vec::new();
        let mut repealed: Vec<String> = Vec::new();
        let mut max_num = norm["last"].as_i64().unwrap_or(0);
        match (extends, position) {
            (true, None) => bail!("the texts extend {id}, which the leyes-pe snapshot lacks"),
            (false, Some(_)) => bail!("the texts add {id}, which the leyes-pe snapshot holds"),
            (true, Some(at)) => {
                let law = &laws[at];
                for (list, kept) in [("articles", &mut live), ("repealed", &mut repealed)] {
                    for num in strings(&law[list]) {
                        let key = normalize_art_key(&num);
                        if replaced(&key) {
                            verbatim.remove(&(id.clone(), key));
                        } else {
                            kept.push(num);
                        }
                    }
                }
                // The last article leyes-pe saw may be one the texts replace.
                let kept_last = live
                    .iter()
                    .chain(&repealed)
                    .filter_map(|num| leading_number(&normalize_art_key(num)))
                    .max()
                    .unwrap_or(0);
                max_num = max_num.max(kept_last);
            }
            (false, None) => {}
        }

        for TextRow {
            art_num,
            is_repealed,
            heading,
            text,
            spij_id,
        } in articles
        {
            if extends && !replaced(&art_num) {
                bail!("{id} art. {art_num}: outside what the documents of its norm stand for");
            }
            if live
                .iter()
                .chain(&repealed)
                .any(|num| normalize_art_key(num) == art_num)
            {
                bail!("{id} art. {art_num}: read twice");
            }
            if is_repealed {
                repealed.push(art_num.clone());
            } else {
                live.push(art_num.clone());
            }
            max_num = max_num.max(leading_number(&art_num).unwrap_or(0));
            verbatim.insert((id.clone(), art_num.clone()), (heading, text));
            applied.articles.push(ReadArticle {
                law_id: id.clone(),
                art_num,
                spij_id,
            });
        }

        match position {
            Some(at) => {
                laws[at]["articles"] = json!(live);
                laws[at]["repealed"] = json!(repealed);
                laws[at]["max_num"] = json!(max_num);
            }
            None => laws.push(json!({
                "id": id,
                "title": norm["title"],
                "short": norm["short"],
                "spij_id": norm["spij_id"],
                "status": "in_force",
                "aliases": norm["aliases"],
                "articles": live,
                "repealed": repealed,
                "max_num": max_num,
            })),
        }
        applied.norms.push(ReadNorm {
            law_id: id,
            extends,
            why: norm["why"].as_str().unwrap_or("").to_string(),
        });
    }
    if let Some(stray) = by_law.keys().next() {
        bail!("the texts hold articles of {stray}, which their manifest does not name");
    }
    Ok(applied)
}

/// Record which norms and articles came from the texts.
pub(crate) fn record(tx: &Transaction<'_>, applied: &AppliedTexts) -> Result<()> {
    let mut insert_norm =
        tx.prepare("INSERT INTO read_norms (law_id, extends, why) VALUES (?1, ?2, ?3)")?;
    for norm in &applied.norms {
        insert_norm.execute(params![norm.law_id, norm.extends, norm.why])?;
    }
    let mut insert_article =
        tx.prepare("INSERT INTO read_articles (law_id, art_num, spij_id) VALUES (?1, ?2, ?3)")?;
    for article in &applied.articles {
        insert_article.execute(params![article.law_id, article.art_num, article.spij_id])?;
    }
    let mut meta = tx.prepare("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)")?;
    meta.execute(params!["texts_sha256", applied.sha256])?;
    meta.execute(params!["texts_fetched_at", applied.fetched_at])?;
    meta.execute(params![
        "texts_articles",
        applied.articles.len().to_string()
    ])?;
    Ok(())
}

impl LexStore {
    /// The SPIJ document an article was read from, when it is not one leyes-pe verified. `None`
    /// also for an index built before the texts existed.
    pub(crate) fn read_from(&self, law_id: &str, art_num: &str) -> Option<String> {
        self.conn
            .query_row(
                "SELECT spij_id FROM read_articles WHERE law_id = ?1 AND art_num = ?2",
                params![law_id, art_num],
                |r| r.get(0),
            )
            .ok()
    }

    /// A value the index build recorded, such as `texts_articles`.
    pub fn meta_value(&self, key: &str) -> Option<String> {
        self.conn
            .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
                r.get(0)
            })
            .ok()
    }

    /// Where SPIJ shows the document `spij_id`.
    pub(crate) fn spij_url_of(spij_id: &str) -> String {
        format!("{SPIJ_BASE}{spij_id}")
    }
}
