use laravel::prelude::*;
use serde_json::json;

use crate::services::lex7;

#[laravel::query]
pub struct ResolveQuery {
    pub q: String,
    #[default = 5]
    #[validate(min_value(1), max_value(25))]
    pub limit: usize,
}

#[laravel::query]
pub struct SearchQuery {
    pub q: String,
    pub law: Option<String>,
    #[default = 10]
    #[validate(min_value(1), max_value(50))]
    pub limit: usize,
}

#[laravel::query]
pub struct CongresoQuery {
    pub q: Option<String>,
    pub pl: Option<String>,
    pub law: Option<String>,
    #[default = 20]
    #[validate(min_value(1), max_value(50))]
    pub limit: usize,
}

#[laravel::input]
#[validate(anyone)]
pub struct VerifyInput {
    #[validate(required, max_length(200_000))]
    pub text: String,
}

pub async fn meta() -> laravel::Result<Json<serde_json::Value>> {
    let db = lex7::open_store()?;
    let mut meta = serde_json::to_value(db.meta()?)?;
    meta["index_tag"] = lex7::index_tag().into();

    Ok(Json(meta))
}

pub async fn resolve(
    Query(query): Query<ResolveQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    let db = lex7::open_store()?;
    let matches = db.resolve_norm(&query.q, query.limit)?;

    Ok(Json(json!({
        "query": query.q,
        "count": matches.len(),
        "matches": matches,
    })))
}

pub async fn article(
    Params((law, art)): Params<(String, String)>,
) -> laravel::Result<Json<serde_json::Value>> {
    let db = lex7::open_store()?;
    let result = db.get_article(&law, &art)?;

    Ok(Json(serde_json::to_value(result)?))
}

pub async fn search(
    Query(query): Query<SearchQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    let db = lex7::open_store()?;
    let hits = db.search_articles(&query.q, query.law.as_deref(), query.limit)?;

    Ok(Json(json!({
        "query": query.q,
        "count": hits.len(),
        "hits": hits,
    })))
}

pub async fn verify(
    Valid(input): Valid<VerifyInput>,
) -> laravel::Result<Json<serde_json::Value>> {
    let db = lex7::open_store()?;
    let report = db.verify_citations(&input.text)?;

    Ok(Json(serde_json::to_value(report)?))
}

pub async fn congreso(
    Query(query): Query<CongresoQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    let db = lex7::open_store()?;
    let res = db.query_congreso(
        query.q.as_deref(),
        query.pl.as_deref(),
        query.law.as_deref(),
        query.limit,
    )?;

    Ok(Json(serde_json::to_value(res)?))
}
