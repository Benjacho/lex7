use laravel::testing::prelude::*;

#[laravel::test]
async fn the_api_reports_laravels_version(app: Application) {
    app.get("/api/version")
        .await
        .assert_ok()
        .assert_json(json!({ "laravel": laravel::VERSION }));
}

#[laravel::test]
async fn the_api_reports_which_index_it_serves(app: Application) {
    app.get("/api/v1/meta")
        .await
        .assert_ok()
        .assert_json_path("laws_count", 85)
        .assert_json_path_where("index_tag", |tag: String| tag.starts_with("index-"));
}

#[laravel::test]
async fn the_api_verifies_peruvian_articles_and_catches_repealed_ones(app: Application) {
    app.get("/api/v1/articles/DS-055-99-EF/34-A")
        .await
        .assert_ok()
        .assert_json_path("status", "repealed")
        .assert_json_path("law_id", "DS-055-99-EF");

    app.get("/api/v1/articles/LEY-29733/40")
        .await
        .assert_ok()
        .assert_json_path("status", "in_force")
        .assert_json_path("law_id", "LEY-29733");
}

#[laravel::test]
async fn the_hosted_mcp_endpoint_lists_and_calls_lex7_tools(app: Application) {
    app.post("/api/mcp")
        .json(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/list"
        }))
        .await
        .assert_ok()
        .assert_json_path("result.tools.0.name", "resolve_norm");

    app.post("/api/mcp")
        .json(json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "get_article",
                "arguments": { "law": "DS-006-2026-JUS", "article": "210" }
            }
        }))
        .await
        .assert_ok()
        .assert_json_path("result.isError", false);
}
