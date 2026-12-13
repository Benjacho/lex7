use std::time::Instant;

use anyhow::{Context, Result, bail};
use lex7_core::bench::{BenchCase, ModelRunRecord};
use lex7_core::{LexStore, mcp};
use reqwest::Client;
use serde_json::{Value, json};

const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1/chat/completions";

pub struct RunConfig {
    pub api_key: String,
    pub model: String,
    pub mode: String, // "raw" | "web_search" | "lex7_mcp" | "web_search+lex7_mcp"
    pub max_tokens: u32,
    pub max_tool_rounds: usize,
    pub temperature: f64,
}

fn openai_tools_from_mcp() -> Value {
    let defs = mcp::tool_definitions();
    let arr = defs.as_array().cloned().unwrap_or_default();
    let tools: Vec<Value> = arr
        .into_iter()
        .map(|t| {
            json!({
                "type": "function",
                "function": {
                    "name": t["name"],
                    "description": t["description"],
                    "parameters": t["inputSchema"]
                }
            })
        })
        .collect();
    Value::Array(tools)
}

fn system_prompt(use_tools: bool) -> &'static str {
    if use_tools {
        "Eres un asistente experto en legislación peruana vigente. \
         Usa siempre las herramientas de lex7 disponibles para verificar artículos en el SPIJ, \
         consultar vigencia, leer texto literal y revisar proyectos del Congreso (SPLey) antes de responder. \
         Responde en español claro y preciso. Cuando el usuario pida un bloque JSON final con veredictos, \
         inclúyelo exactamente en el formato solicitado."
    } else {
        "Eres un asistente experto en legislación peruana vigente. \
         Responde en español claro y preciso. Cuando el usuario pida un bloque JSON final con veredictos, \
         inclúyelo exactamente en el formato solicitado."
    }
}

pub async fn run_case(
    client: &Client,
    store: &LexStore,
    cfg: &RunConfig,
    case: &BenchCase,
) -> Result<ModelRunRecord> {
    let use_web = cfg.mode == "web_search" || cfg.mode == "web_search+lex7_mcp";
    let use_lex7 = cfg.mode == "lex7_mcp" || cfg.mode == "web_search+lex7_mcp";

    let mut messages: Vec<Value> = vec![
        json!({ "role": "system", "content": system_prompt(use_lex7) }),
        json!({ "role": "user", "content": case.prompt }),
    ];

    let tools = if use_lex7 {
        Some(openai_tools_from_mcp())
    } else {
        None
    };

    let started = Instant::now();
    let mut total_cost_usd = 0.0f64;
    let mut tool_calls_count = 0usize;
    let mut final_text = String::new();

    for _round in 0..=cfg.max_tool_rounds {
        let mut body = json!({
            "model": cfg.model,
            "messages": messages,
            "temperature": cfg.temperature,
            "max_tokens": cfg.max_tokens,
            "usage": { "include": true }
        });

        if use_web {
            body["plugins"] = json!([{ "id": "web", "max_results": 5 }]);
        }
        if let Some(ref t) = tools {
            body["tools"] = t.clone();
            body["tool_choice"] = json!("auto");
        }

        let resp = client
            .post(OPENROUTER_URL)
            .bearer_auth(&cfg.api_key)
            .header("HTTP-Referer", "https://github.com/Benjacho/lex7")
            .header("X-Title", "lex7-bench (Legal Peru AI Index)")
            .json(&body)
            .send()
            .await
            .context("OpenRouter HTTP request failed")?;

        let status = resp.status();
        let raw_text = resp.text().await?;
        if !status.is_success() {
            bail!("OpenRouter error {status}: {raw_text}");
        }

        let parsed: Value = serde_json::from_str(&raw_text)
            .with_context(|| format!("invalid OpenRouter JSON: {raw_text}"))?;

        if let Some(cost) = parsed.pointer("/usage/cost").and_then(|v| v.as_f64()) {
            total_cost_usd += cost;
        }

        let msg = parsed
            .pointer("/choices/0/message")
            .cloned()
            .unwrap_or_else(|| json!({}));

        let content = msg
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let pending_calls = msg
            .get("tool_calls")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        if !use_lex7 || pending_calls.is_empty() {
            final_text = content;
            break;
        }

        messages.push(msg);

        for tc in pending_calls {
            let call_id = tc["id"].as_str().unwrap_or("call_0").to_string();
            let fn_name = tc.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("");
            let fn_args_raw = tc
                .pointer("/function/arguments")
                .and_then(|v| v.as_str())
                .unwrap_or("{}");
            let fn_args: Value = serde_json::from_str(fn_args_raw).unwrap_or_else(|_| json!({}));

            let rpc_req = json!({
                "jsonrpc": "2.0",
                "id": tool_calls_count + 1,
                "method": "tools/call",
                "params": {
                    "name": fn_name,
                    "arguments": fn_args
                }
            });
            let (rpc_resp, _trace) = mcp::handle_request_with_trace(store, &rpc_req);
            let tool_text = rpc_resp
                .as_ref()
                .and_then(|v| v.pointer("/result/content/0/text"))
                .and_then(|v| v.as_str())
                .unwrap_or("{\"error\":\"empty tool output\"}")
                .to_string();

            tool_calls_count += 1;
            messages.push(json!({
                "role": "tool",
                "tool_call_id": call_id,
                "content": tool_text
            }));
        }
    }

    Ok(ModelRunRecord {
        case_id: case.id.clone(),
        model: cfg.model.clone(),
        mode: cfg.mode.clone(),
        response: final_text,
        latency_ms: started.elapsed().as_millis() as u64,
        cost_usd: (total_cost_usd * 1_000_000.0).round() / 1_000_000.0,
        tool_calls: tool_calls_count,
    })
}
