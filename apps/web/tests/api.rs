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
        // 85 norms come from leyes-pe; an index with texts read from SPIJ holds more.
        .assert_json_path_where("laws_count", |laws: u64| laws >= 85)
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
async fn the_mcp_verifier_says_which_citations_it_could_not_check(app: Application) {
    app.post("/api/mcp")
        .json(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "verify_citations",
                "arguments": { "text": "Conforme al art. 431.1 del CPP. El artículo 283 es claro." }
            }
        }))
        .await
        .assert_ok()
        .assert_json_path("result.isError", false)
        .assert_json_path_where("result.content.0.text", |text: String| {
            let report: serde_json::Value = serde_json::from_str(&text).unwrap();
            report["live_citations_count"] == 1
                && report["verified_citations"][0]["law_id"] == "DL-957"
                && report["unchecked_count"] == 1
                && report["unchecked"][0]["reason"] == "norm_not_identified"
                && report["notice"].is_string()
        });
}

#[laravel::test]
async fn the_mcp_verifier_checks_the_citations_the_model_lists(app: Application) {
    app.post("/api/mcp")
        .json(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "verify_citations",
                "arguments": {
                    "text": "Rige el artículo 255.2 concordante con el artículo 283 del Código Procesal Penal.",
                    "citations": [
                        { "law": "CPP", "article": "283", "quote": "artículo 283 del Código Procesal Penal" },
                        { "law": "Código Civil", "article": "1969", "quote": "artículo 1969 del Código Civil" }
                    ]
                }
            }
        }))
        .await
        .assert_ok()
        .assert_json_path("result.isError", false)
        .assert_json_path_where("result.content.0.text", |text: String| {
            let report: serde_json::Value = serde_json::from_str(&text).unwrap();
            let verified = report["verified_citations"].as_array().unwrap();
            let source_of = |article: &str| {
                verified
                    .iter()
                    .find(|c| c["article"] == article)
                    .map(|c| c["source"].clone())
            };
            source_of("283") == Some(json!("list"))
                && source_of("255") == Some(json!("text"))
                && report["unchecked"][0]["reason"] == "quote_not_in_text"
        });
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
