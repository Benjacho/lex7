use std::fs;
use std::path::PathBuf;

use lex7_core::{LexStore, SnapshotMeta};
use serde_json::{Value, json};

pub fn open_store() -> laravel::Result<LexStore> {
    let path = db_path();
    Ok(LexStore::open(&path)?)
}

pub fn db_path() -> PathBuf {
    if let Ok(path) = std::env::var("LEX7_DB_PATH") {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }

    let workspace_db = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/lex7.sqlite");
    if workspace_db.exists() {
        return workspace_db;
    }

    PathBuf::from("data/lex7.sqlite")
}

pub fn bench_dir() -> PathBuf {
    if let Ok(path) = std::env::var("LEX7_BENCH_DIR") {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }

    let workspace_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/bench");
    if workspace_dir.exists() {
        return workspace_dir;
    }

    PathBuf::from("data/bench")
}

/// Release tag of the index pinned in `data/index.lock`, so a deploy can be matched to the
/// index it serves. A hand-built local database may differ from the pin.
pub fn index_tag() -> Option<String> {
    let lock = fs::read_to_string(db_path().parent()?.join("index.lock")).ok()?;
    lock.lines()
        .find_map(|line| line.strip_prefix("INDEX_TAG="))
        .map(|tag| tag.trim().to_string())
}

pub fn snapshot_meta_value() -> Value {
    match open_store().and_then(|s| Ok(s.meta()?)) {
        Ok(m) => serde_json::to_value(m).unwrap_or_else(|_| fallback_meta()),
        Err(_) => fallback_meta(),
    }
}

fn fallback_meta() -> Value {
    serde_json::to_value(SnapshotMeta {
        snapshot_date: "10/12/2026".into(),
        source: "MINJUSDH SPIJ via leyes-pe".into(),
        laws_count: 85,
        articles_count: 10963,
        verbatim_articles_count: 10963,
        congreso_findings_count: 17,
    })
    .unwrap_or_else(|_| json!({}))
}

pub fn load_leaderboard(filename: &str) -> Option<Value> {
    let path = bench_dir().join(filename);
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn load_sha256_sums() -> Vec<Value> {
    let path = bench_dir().join("SHA256SUMS.txt");
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let hash = parts.next()?;
            let file = parts.next()?;
            Some(json!({ "hash": hash, "file": file }))
        })
        .collect()
}
