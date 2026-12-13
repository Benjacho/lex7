use std::path::PathBuf;

use lex7_core::LexStore;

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
