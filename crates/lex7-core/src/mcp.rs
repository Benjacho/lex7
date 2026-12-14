use std::time::Instant;

use serde_json::{Value, json};

use crate::store::LexStore;

pub const PROTOCOL_VERSION: &str = "2024-11-05";

#[derive(Debug, Clone)]
pub struct CallTrace {
    pub method: String,
    pub tool: Option<String>,
    pub latency_ms: f64,
    pub ok: bool,
    pub response_bytes: usize,
}

/// Shared JSON-RPC 2.0 MCP handler usable by BOTH:
/// - `lex7-mcp` (local stdio transport)
/// - `apps/web` (`laravel-rust` hosted Streamable HTTP `POST /mcp`)
pub fn handle_request(store: &LexStore, req: &Value) -> Option<Value> {
    handle_request_with_trace(store, req).0
}

pub fn handle_request_with_trace(store: &LexStore, req: &Value) -> (Option<Value>, CallTrace) {
    let started = Instant::now();
    let method = req
        .get("method")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let id = req.get("id").cloned();

    // JSON-RPC notifications have no id and expect no response
    if id.is_none() && method.starts_with("notifications/") {
        return (
            None,
            CallTrace {
                method,
                tool: None,
                latency_ms: started.elapsed().as_secs_f64() * 1000.0,
                ok: true,
                response_bytes: 0,
            },
        );
    }

    let id = id.unwrap_or(Value::Null);
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    let (resp, tool, ok) = match method.as_str() {
        "initialize" => (
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": "lex7",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
            None,
            true,
        ),
        "ping" => (
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {}
            }),
            None,
            true,
        ),
        "tools/list" => (
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "tools": tool_definitions()
                }
            }),
            None,
            true,
        ),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let outcome = dispatch_tool(store, &name, &args);
            let elapsed_ms = (started.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
            match outcome {
                Ok(payload) => (
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
                            }],
                            "_meta": {
                                "tool": name,
                                "latency_ms": elapsed_ms
                            },
                            "isError": false
                        }
                    }),
                    Some(name),
                    true,
                ),
                Err(err) => (
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": format!("lex7 error: {err}")
                            }],
                            "_meta": {
                                "tool": name,
                                "latency_ms": elapsed_ms
                            },
                            "isError": true
                        }
                    }),
                    Some(name),
                    false,
                ),
            }
        }
        _ => (
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": -32601,
                    "message": format!("Method not found: {method}")
                }
            }),
            None,
            false,
        ),
    };

    let response_bytes = resp.to_string().len();
    let latency_ms = (started.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
    (
        Some(resp),
        CallTrace {
            method,
            tool,
            latency_ms,
            ok,
            response_bytes,
        },
    )
}

pub fn tool_definitions() -> Value {
    let readonly = json!({
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true,
        "openWorldHint": false
    });
    json!([
        {
            "name": "resolve_norm",
            "title": "Resolve Peruvian Legal Norm",
            "description": "Resolve a fuzzy Peruvian legal norm name or identifier (e.g. 'LPAG', 'Ley del IGV', 'Ley 32069', 'Código Civil', 'D.S. 055-99-EF') to its canonical SPIJ ID, status (in_force/repealed), replacement norm, and whether the index is complete.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Norm name, alias, or number" },
                    "limit": { "type": "integer", "default": 5 }
                },
                "required": ["query"]
            }
        },
        {
            "name": "get_article",
            "title": "Get Official SPIJ Article & Findings",
            "description": "Verify whether a specific article of a Peruvian norm is in_force, repealed, missing, or unverifiable against the official MINJUSDH SPIJ snapshot, return its verbatim official text, and include any machine-checked Lean 4 statutory findings/theorems (with exact GitHub line links) attached to that article.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "law": { "type": "string", "description": "Canonical ID or common name (e.g. 'DS-006-2026-JUS', 'LPAG', 'LEY-29733')" },
                    "article": { "type": "string", "description": "Article designation (e.g. '233', '34-A', 'TP-I' or 'VI del Título Preliminar', 'UNICO')" }
                },
                "required": ["law", "article"]
            }
        },
        {
            "name": "search_articles",
            "title": "Search Peruvian Statutes (SPIJ)",
            "description": "Full-text SQLite FTS5 search over indexed Peruvian statutory articles and titles.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search terms in Spanish" },
                    "law": { "type": "string", "description": "Optional norm filter (canonical ID or common name)" },
                    "limit": { "type": "integer", "default": 10 }
                },
                "required": ["query"]
            }
        },
        {
            "name": "verify_citations",
            "title": "Audit Peruvian Legal Citations",
            "description": "Deterministically audit Peruvian statutory citations, repealed laws, and extinct public agencies (OSCE, CNM, CONASEV, PROMUDEH, etc.) inside any legal brief, draft, or LLM output. Reads the forms rulings use (art. 431.1 del CPP, arts. 268 y 269 del NCPP). Zero counts do not mean a clean text: `mentions_count` is how many article mentions were found, `unchecked` lists the ones that could not be verified (norm not identified, ambiguous, or outside the index) and `notice` says so in words. Check `unchecked` items one by one with get_article. Case law is not covered.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "Legal text or draft response to audit" }
                },
                "required": ["text"]
            }
        },
        {
            "name": "query_congreso",
            "title": "Query Peruvian Congress Bills (2026-2031)",
            "description": "Search 2026-2031 bicameral Peruvian Congress bills (SPLey) and verbatim-verified constitutional/statutory collisions that web search cannot reliably read.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Optional topic or keyword search" },
                    "pl": { "type": "string", "description": "Optional bill ID or number (e.g. '00721-2026-2031-CD' or '00040')" },
                    "law": { "type": "string", "description": "Optional impacted law filter (e.g. 'CON-1993', 'LEY-28611')" },
                    "limit": { "type": "integer", "default": 10 }
                }
            }
        }
    ])
}

fn dispatch_tool(store: &LexStore, name: &str, args: &Value) -> anyhow::Result<Value> {
    match name {
        "resolve_norm" => {
            let q = args
                .get("query")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("missing required parameter 'query'"))?;
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(5) as usize;
            let matches = store.resolve_norm(q, limit)?;
            Ok(json!({ "query": q, "count": matches.len(), "matches": matches }))
        }
        "get_article" => {
            let law = args
                .get("law")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("missing required parameter 'law'"))?;
            let article = args
                .get("article")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("missing required parameter 'article'"))?;
            let res = store.get_article(law, article)?;
            Ok(serde_json::to_value(res)?)
        }
        "search_articles" => {
            let query = args
                .get("query")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("missing required parameter 'query'"))?;
            let law = args.get("law").and_then(|v| v.as_str());
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
            let hits = store.search_articles(query, law, limit)?;
            Ok(json!({ "query": query, "count": hits.len(), "hits": hits }))
        }
        "verify_citations" => {
            let text = args
                .get("text")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("missing required parameter 'text'"))?;
            let report = store.verify_citations(text)?;
            Ok(serde_json::to_value(report)?)
        }
        "query_congreso" => {
            let query = args.get("query").and_then(|v| v.as_str());
            let pl = args.get("pl").and_then(|v| v.as_str());
            let law = args.get("law").and_then(|v| v.as_str());
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
            let res = store.query_congreso(query, pl, law, limit)?;
            Ok(serde_json::to_value(res)?)
        }
        other => Err(anyhow::anyhow!("unknown tool '{other}'")),
    }
}
