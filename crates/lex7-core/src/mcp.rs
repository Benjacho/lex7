use std::time::Instant;

use serde_json::{Value, json};

use crate::catalog::CatalogLookup;
use crate::model::CitedArticle;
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
            "description": "Resolve a fuzzy Peruvian legal norm name or identifier (e.g. 'LPAG', 'Ley del IGV', 'Ley 32069', 'Código Civil', 'D.S. 055-99-EF') to its canonical SPIJ ID, status (in_force/repealed), replacement norm, and whether the index is complete. `matches` are the norms whose articles lex7 holds. When the query carries a kind and number ('Ley 30933', 'Decreto Legislativo 1341', 'D.S. 004-2019-JUS'), `catalog` says what SPIJ lists under it even when lex7 has no text: `listed` with the norm's title, publication date and `fund` (`historico` means SPIJ holds it only in its historical set, where it files norms no longer in force; `vigente` alone does not prove it is in force) and `level` (0: no text in lex7, 3: text indexed); `not_listed` when the number is past `last_number`, the last one SPIJ listed for that kind on `as_of`, so no such norm had been issued; or `undetermined` when SPIJ's listing does not have the number and lex7 cannot tell whether the norm exists.",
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
            "description": "Verify whether a specific article of a Peruvian norm is in_force, repealed, missing, or unverifiable against the official MINJUSDH SPIJ snapshot, return its verbatim official text, and include any machine-checked Lean 4 statutory findings/theorems (with exact GitHub line links) attached to that article. For a norm lex7 holds no text for, the answer is `unverifiable` with reason `norm_without_text` and the norm as SPIJ lists it (it exists; its articles cannot be checked here), `norm_not_listed` when the number is past the last one SPIJ lists for that kind, so no such norm had been issued when the catalog was fetched, or `norm_not_in_index` when SPIJ's listing does not have the number and lex7 cannot tell whether the norm exists. `text_level: read` marks an article whose text was read from SPIJ but not modeled or cross-checked by leyes-pe; `spij_url` is then the document it was read from.",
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
            "description": "Find Peruvian statutory articles by topic when you do not know the article number. Write the query in Spanish, as keywords or as a plain question; results are ranked by relevance and not every word has to match. Each hit gives the norm, the article number, its heading and a snippet: call get_article for the full official text and whether it is in force. Searches only the norms in the lex7 index (use resolve_norm to check whether a norm is covered); case law is not covered.",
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
            "description": "Check Peruvian statutory citations against the official consolidated text (SPIJ): does each article exist, is it in force, is the law repealed. YOU read the document and lex7 checks it: pass `citations` with EVERY article the text cites, including the ones written loosely (an abbreviation, a Roman numeral, 'el citado artículo', an article whose law is named sentences earlier), each with the law you read it as, the article, and the literal words of the text. Name the exact norm: when the text means an earlier version or a replaced law, say which one with its number ('Código Procesal Constitucional de 2004, Ley 28237', not just 'Código Procesal Constitucional', which is today's Ley 31307). Pass the full `text` as well: lex7 confirms every quote is really in it, reads it on its own, and reports the citations your list left out (`source: \"text\"`). Every citation comes back either in `verified_citations` (status in_force, repealed, missing or unverifiable, with the article's `heading` so you can confirm it is the provision the text means; `text_level: read` when its text was read from SPIJ but not cross-checked by leyes-pe) or in `unchecked` with a reason: norm_without_text (SPIJ lists the norm, returned in `norm` with its title, date and `fund`, but lex7 has no text to check the article against; `fund: historico` means SPIJ holds it only in its historical set, where it files norms no longer in force), norm_not_listed (the number is past `last_number`, the last one SPIJ listed for that kind on `as_of`, so no such norm had been issued: check the number), norm_not_in_index (lex7 cannot tell which norm it is or whether it exists: it may be one SPIJ does not list, or newer than the catalog), norm_repealed, quote_not_in_text, norm_not_identified, norm_ambiguous, article_ambiguous. Zero counts never mean a clean text: read `notice` and `unchecked`. Also flags repealed laws and extinct agencies (OSCE, CNM, CONASEV) named in the text. Sending only `text` still works, but then lex7 reads citations with fixed patterns and misses unusual forms. Case law (TC, Corte Suprema) is not covered.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "citations": {
                        "type": "array",
                        "description": "Every article citation you read in the text, one item per cited article",
                        "items": {
                            "type": "object",
                            "properties": {
                                "law": { "type": "string", "description": "The norm, as written or as you identified it: 'Código Procesal Penal', 'CPP', 'Ley 27444', 'DL-957'" },
                                "article": { "type": "string", "description": "The article only, without subdivisions: '283', '45-A', 'VI del Título Preliminar'" },
                                "quote": { "type": "string", "description": "The exact words of the text that carry the citation, copied literally" }
                            },
                            "required": ["law", "article", "quote"]
                        }
                    },
                    "text": { "type": "string", "description": "The full legal text the citations come from" }
                }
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

/// What SPIJ lists under the kind and number a query carries; nothing when it carries none.
fn catalog_answer(store: &LexStore, query: &str) -> Option<Value> {
    match store.catalog_lookup(query) {
        CatalogLookup::Listed(found) => Some(json!({ "status": "listed", "norms": found })),
        CatalogLookup::NotListed { kind, number, last_number, as_of } => Some(json!({
            "status": "not_listed",
            "kind": kind,
            "number": number,
            "last_number": last_number,
            "as_of": as_of,
        })),
        CatalogLookup::Undetermined { kind, number, as_of } => Some(json!({
            "status": "undetermined",
            "kind": kind,
            "number": number,
            "as_of": as_of,
        })),
        CatalogLookup::Unknown => None,
    }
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
            let mut out = json!({ "query": q, "count": matches.len(), "matches": matches });
            if let Some(catalog) = catalog_answer(store, q) {
                out["catalog"] = catalog;
            }
            Ok(out)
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
            // A name that gives a kind and number is the norm the catalog lists under it,
            // whatever else it resembles.
            let lookup = store.catalog_lookup(law);
            let by_number = match &lookup {
                CatalogLookup::Listed(found) => found.first().and_then(|norm| norm.law_id.clone()),
                _ => None,
            };
            let direct = match by_number {
                Some(law_id) => store.get_article(&law_id, article),
                None if lookup.names_a_decree() => Err(anyhow::anyhow!("unknown norm: '{law}'")),
                None => store.get_article(law, article),
            };
            match direct {
                Ok(res) => Ok(serde_json::to_value(res)?),
                // Any other failure (a malformed article, say) is not about the norm.
                Err(err) if !err.to_string().starts_with("unknown norm") => Err(err),
                // Not a norm of the article index: say whether it exists at all.
                Err(err) => match lookup {
                    CatalogLookup::Listed(found) => {
                        let norm = &found[0];
                        Ok(json!({
                            "status": "unverifiable",
                            "reason": "norm_without_text",
                            "article": article,
                            "norm": norm,
                            "explanation": format!(
                                "SPIJ lista {} N.° {} ({}), pero lex7 no tiene su texto: el artículo no se puede verificar aquí.{}",
                                norm.kind,
                                norm.number,
                                norm.title,
                                if norm.fund == "historico" { " SPIJ la tiene solo en su fondo histórico, donde archiva las normas que ya no rigen." } else { "" }
                            ),
                        }))
                    }
                    CatalogLookup::NotListed { kind, number, last_number, as_of } => Ok(json!({
                        "status": "unverifiable",
                        "reason": "norm_not_listed",
                        "article": article,
                        "last_number": last_number,
                        "as_of": as_of,
                        "explanation": format!(
                            "SPIJ no lista ninguna norma de tipo {kind} con el número {number}: en su listado al {as_of}, esa numeración llegaba hasta el {last_number}. Revise el número y el tipo de norma."
                        ),
                    })),
                    CatalogLookup::Undetermined { kind, number, as_of } => Ok(json!({
                        "status": "unverifiable",
                        "reason": "norm_not_in_index",
                        "article": article,
                        "as_of": as_of,
                        "explanation": format!(
                            "lex7 no tiene el texto de {kind} N.° {number} y el listado de SPIJ al {as_of} no la incluye. No se puede afirmar que no exista: SPIJ no lista todas las normas, y puede ser posterior a esa fecha."
                        ),
                    })),
                    CatalogLookup::Unknown => Err(err),
                },
            }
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
            let text = args.get("text").and_then(|v| v.as_str());
            let report = match args.get("citations") {
                Some(list) if !list.is_null() => {
                    let citations: Vec<CitedArticle> = serde_json::from_value(list.clone())
                        .map_err(|e| anyhow::anyhow!("invalid 'citations': {e}"))?;
                    store.verify_citation_list(&citations, text)?
                }
                _ => store.verify_citations(
                    text.ok_or_else(|| anyhow::anyhow!("pass 'citations', 'text', or both"))?,
                )?,
            };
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
