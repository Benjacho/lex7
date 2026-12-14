use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::{mcp, norms};

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));

    route.get("/mcp", mcp::probe);
    route.post("/mcp", mcp::store);

    route.get("/v1/meta", norms::meta);
    route.get("/v1/resolve", norms::resolve);
    route.get("/v1/articles/{law}/{art}", norms::article);
    route.get("/v1/search", norms::search);
    route.post("/v1/verify", norms::verify);
    route.get("/v1/congreso", norms::congreso);
}
