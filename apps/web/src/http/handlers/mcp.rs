use laravel::http::{HeaderValue, StatusCode, header};
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{ApiKey, McpUsageLog, Organization, User};
use crate::services::{lex7, workos};

struct ResolvedCaller {
    auth_kind: &'static str,
    user_id: Option<i64>,
    organization_id: Option<i64>,
}

async fn authenticate_mcp(request: &Request) -> Result<ResolvedCaller, Response> {
    let cfg = workos::WorkOsConfig::from_env();
    let bearer = request
        .header("authorization")
        .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            request
                .header("x-lex7-api-key")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });

    let Some(token) = bearer else {
        if cfg.mcp_auth_required {
            return Err(unauthorized_mcp_response(&cfg));
        }
        return Ok(ResolvedCaller {
            auth_kind: "public",
            user_id: None,
            organization_id: None,
        });
    };

    // 1. Static org-scoped API key (`lex7_...`) for Cursor, CI, and REST/MCP devs
    if token.starts_with("lex7_") {
        let key_hash = workos::sha256_hex(&token);
        let found = ApiKey::query()
            .filter(ApiKey::key_hash.eq(key_hash) & ApiKey::revoked_at.is_null())
            .first()
            .await
            .ok()
            .flatten();

        let Some(mut key) = found else {
            return Err(unauthorized_mcp_response(&cfg));
        };

        let _ = update!(key {
            last_used_at: Some(laravel::now()),
        })
        .await;

        return Ok(ResolvedCaller {
            auth_kind: "api_key",
            user_id: Some(key.user_id as i64),
            organization_id: Some(key.organization_id as i64),
        });
    }

    // 2. WorkOS AuthKit OAuth 2.1 RS256 JWT (Claude.ai, Claude Desktop, ChatGPT)
    let verified = workos::verify_mcp_jwt(&cfg, &token)
        .await
        .map_err(|_| unauthorized_mcp_response(&cfg))?;

    let user = User::query()
        .filter(User::workos_user_id.eq(Some(verified.sub.clone())))
        .first()
        .await
        .ok()
        .flatten();

    let org = if let Some(ref w_org) = verified.org_id {
        Organization::query()
            .filter(Organization::workos_org_id.eq(Some(w_org.clone())))
            .first()
            .await
            .ok()
            .flatten()
    } else {
        None
    };

    Ok(ResolvedCaller {
        auth_kind: "workos_jwt",
        user_id: user.as_ref().map(|u| u.id as i64),
        organization_id: org
            .as_ref()
            .map(|o| o.id as i64)
            .or_else(|| user.as_ref().and_then(|u| u.current_organization_id)),
    })
}

fn unauthorized_mcp_response(cfg: &workos::WorkOsConfig) -> Response {
    let mut resp = (
        StatusCode::UNAUTHORIZED,
        Json(json!({
            "error": "unauthorized",
            "message": "Authentication required. Connect via WorkOS OAuth 2.1 or pass a valid lex7 API key."
        })),
    )
        .into_response();

    let challenge = format!(
        "Bearer resource_metadata=\"{}\"",
        cfg.resource_metadata_url()
    );
    if let Ok(val) = HeaderValue::from_str(&challenge) {
        resp.headers_mut().insert(header::WWW_AUTHENTICATE, val);
    }
    resp
}

/// MCP Streamable HTTP `GET /api/mcp` probe: enforces OAuth 2.1 `401 + WWW-Authenticate`
/// when auth is required, and returns `405` (no server-initiated SSE stream) once authenticated.
pub async fn probe(request: Request) -> laravel::Result<Response> {
    if let Err(resp) = authenticate_mcp(&request).await {
        return Ok(resp);
    }
    Ok(StatusCode::METHOD_NOT_ALLOWED.into_response())
}

pub async fn store(request: Request) -> laravel::Result<Response> {
    let caller = match authenticate_mcp(&request).await {
        Ok(c) => c,
        Err(resp) => return Ok(resp),
    };

    let raw = request.content().or_abort(400)?;
    let payload: Value = serde_json::from_slice(raw)?;

    let db = lex7::open_store()?;
    let (resp_opt, trace) = lex7_core::mcp::handle_request_with_trace(&db, &payload);
    tracing::info!(
        auth_kind = caller.auth_kind,
        org_id = caller.organization_id,
        user_id = caller.user_id,
        method = %trace.method,
        tool = trace.tool.as_deref().unwrap_or("-"),
        latency_ms = trace.latency_ms,
        ok = trace.ok,
        response_bytes = trace.response_bytes,
        "lex7.mcp.request"
    );

    let detail = summarize_tool_detail(trace.tool.as_deref(), &payload);

    // Best-effort usage telemetry for organization dashboard
    let _ = create!(McpUsageLog {
        organization_id: caller.organization_id,
        user_id: caller.user_id,
        auth_kind: caller.auth_kind.to_string(),
        method: trace.method.clone(),
        tool_name: trace.tool.clone(),
        detail,
        latency_ms: trace.latency_ms as i64,
        ok: trace.ok,
    })
    .await;

    match resp_opt {
        Some(resp) => Ok(Json(resp).into_response()),
        None => Ok((StatusCode::ACCEPTED, Json(json!({ "ok": true }))).into_response()),
    }
}

/// Privacy-safe summary of what was queried (never stores private draft text).
fn summarize_tool_detail(tool: Option<&str>, payload: &Value) -> Option<String> {
    let args = payload.get("params").and_then(|p| p.get("arguments"))?;
    let raw = match tool? {
        "get_article" => {
            let law = args.get("law").and_then(|v| v.as_str()).unwrap_or("").trim();
            let art = args
                .get("article")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if law.is_empty() && art.is_empty() {
                return None;
            }
            format!("{law} · Art. {art}")
        }
        "resolve_norm" => {
            let q = args.get("query").and_then(|v| v.as_str())?.trim();
            if q.is_empty() {
                return None;
            }
            q.to_string()
        }
        "search_articles" => {
            let q = args.get("query").and_then(|v| v.as_str())?.trim();
            if q.is_empty() {
                return None;
            }
            match args.get("law").and_then(|v| v.as_str()).map(str::trim) {
                Some(law) if !law.is_empty() => format!("«{q}» ({law})"),
                _ => format!("«{q}»"),
            }
        }
        "query_congreso" => {
            if let Some(pl) = args
                .get("pl")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                format!("PL {pl}")
            } else if let Some(q) = args
                .get("query")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                format!("«{q}»")
            } else if let Some(law) = args
                .get("law")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                law.to_string()
            } else {
                return None;
            }
        }
        "verify_citations" => {
            let words = args
                .get("text")
                .and_then(|v| v.as_str())
                .map(|t| t.split_whitespace().count())
                .unwrap_or(0);
            if words > 0 {
                format!("Borrador ({words} palabras)")
            } else {
                "Auditoría de texto".to_string()
            }
        }
        _ => return None,
    };

    let truncated: String = raw.chars().take(90).collect();
    Some(truncated)
}
