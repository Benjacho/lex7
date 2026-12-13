use laravel::http::StatusCode;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::services::lex7;

pub async fn store(request: Request) -> laravel::Result<Response> {
    let raw = request.content().or_abort(400)?;
    let payload: Value = serde_json::from_slice(raw)?;

    let db = lex7::open_store()?;
    let (resp_opt, trace) = lex7_core::mcp::handle_request_with_trace(&db, &payload);
    tracing::info!(
        method = %trace.method,
        tool = trace.tool.as_deref().unwrap_or("-"),
        latency_ms = trace.latency_ms,
        ok = trace.ok,
        response_bytes = trace.response_bytes,
        "lex7.mcp.request"
    );

    match resp_opt {
        Some(resp) => Ok(Json(resp).into_response()),
        None => Ok((StatusCode::ACCEPTED, Json(json!({ "ok": true }))).into_response()),
    }
}
