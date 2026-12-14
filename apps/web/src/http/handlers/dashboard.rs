use std::collections::HashMap;

use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::auth::ensure_personal_organization;
use crate::models::{ApiKey, McpUsageLog, Organization, OrganizationMembership, User};
use crate::services::workos::{self, WorkOsConfig};

#[laravel::input]
#[validate(authenticated)]
pub struct CreateOrganizationInput {
    #[validate(required, min_length(2), max_length(120))]
    pub name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateApiKeyInput {
    #[validate(required, min_length(2), max_length(80))]
    pub name: String,
}

#[laravel::auth::page(home)]
pub async fn show(
    Authenticated(user): Authenticated<User>,
    session: Session,
) -> laravel::Result<Page> {
    let preferred = user.current_organization_id;
    let user = ensure_personal_organization(user, preferred).await?;
    let active_org_id = user.current_organization_id.unwrap_or(0) as u64;

    let memberships = OrganizationMembership::query()
        .filter(OrganizationMembership::user_id.eq(user.id))
        .with(OrganizationMembership::organization)
        .order_by(OrganizationMembership::id.asc())
        .get()
        .await?;

    let organizations: Vec<serde_json::Value> = memberships
        .iter()
        .filter_map(|m| {
            m.organization.try_loaded().map(|o| {
                json!({
                    "id": o.id,
                    "name": o.name,
                    "slug": o.slug,
                    "plan": o.plan,
                    "role": m.role,
                    "workos_org_id": o.workos_org_id,
                })
            })
        })
        .collect();

    let active_org = Organization::query().find(active_org_id).await?;

    let org_members = OrganizationMembership::query()
        .filter(OrganizationMembership::organization_id.eq(active_org_id))
        .with(OrganizationMembership::user)
        .order_by(OrganizationMembership::id.asc())
        .get()
        .await?;

    let members: Vec<serde_json::Value> = org_members
        .iter()
        .filter_map(|m| {
            m.user.try_loaded().map(|u| {
                json!({
                    "id": u.id,
                    "name": u.name,
                    "email": u.email,
                    "role": m.role,
                })
            })
        })
        .collect();

    let api_keys = ApiKey::query()
        .filter(
            ApiKey::organization_id.eq(active_org_id) & ApiKey::revoked_at.is_null(),
        )
        .order_by(ApiKey::id.desc())
        .get()
        .await?;

    let all_org_calls = McpUsageLog::query()
        .filter(
            McpUsageLog::organization_id.eq(Some(active_org_id as i64))
                & McpUsageLog::tool_name.is_not_null(),
        )
        .order_by(McpUsageLog::id.desc())
        .limit(2000)
        .get()
        .await?;

    let total_usage_count = McpUsageLog::query()
        .filter(
            McpUsageLog::organization_id.eq(Some(active_org_id as i64))
                & McpUsageLog::tool_name.is_not_null(),
        )
        .count()
        .await
        .unwrap_or(all_org_calls.len() as u64);

    let metrics = compute_usage_metrics(&all_org_calls, total_usage_count);
    let recent_usage: Vec<McpUsageLog> = all_org_calls.into_iter().take(15).collect();

    let new_api_key: Option<String> = session.pull("new_api_key");
    let cfg = WorkOsConfig::from_env();

    Ok(inertia::render(
        "Dashboard",
        props! {
            activeOrganization => active_org,
            organizations => organizations,
            members => members,
            apiKeys => api_keys,
            metrics => metrics,
            recentUsage => recent_usage,
            newApiKey => new_api_key,
            mcpUrl => cfg.mcp_resource_url.clone(),
            workosConfigured => cfg.is_configured(),
            mcpAuthRequired => cfg.mcp_auth_required,
        },
    ))
}

fn compute_usage_metrics(calls: &[McpUsageLog], total_count: u64) -> serde_json::Value {
    let sample_len = calls.len();
    let ok_count = calls.iter().filter(|c| c.ok).count();
    let failed_count = sample_len.saturating_sub(ok_count);
    let success_rate = if sample_len == 0 {
        100.0
    } else {
        ((ok_count as f64 / sample_len as f64) * 1000.0).round() / 10.0
    };

    let mut latencies: Vec<i64> = calls.iter().map(|c| c.latency_ms).collect();
    latencies.sort_unstable();
    let p50_latency_ms = if latencies.is_empty() {
        0
    } else {
        latencies[latencies.len() / 2]
    };
    let p95_latency_ms = if latencies.is_empty() {
        0
    } else {
        let idx = ((latencies.len() as f64) * 0.95).ceil() as usize;
        latencies[idx.saturating_sub(1).min(latencies.len() - 1)]
    };

    // Breakdown by tool
    let mut tool_map: HashMap<String, (u64, i64)> = HashMap::new();
    let mut source_map: HashMap<String, u64> = HashMap::new();
    let mut detail_map: HashMap<String, u64> = HashMap::new();
    let mut timestamps: Vec<String> = Vec::with_capacity(sample_len);

    for c in calls {
        let tool_key = c
            .tool_name
            .clone()
            .unwrap_or_else(|| c.method.clone());
        let entry = tool_map.entry(tool_key).or_insert((0, 0));
        entry.0 += 1;
        entry.1 += c.latency_ms;

        *source_map.entry(c.auth_kind.clone()).or_insert(0) += 1;

        if let Some(ref d) = c.detail {
            let trimmed = d.trim();
            if !trimmed.is_empty() {
                *detail_map.entry(trimmed.to_string()).or_insert(0) += 1;
            }
        }

        if let Ok(serde_json::Value::String(ts)) = serde_json::to_value(c.created_at) {
            timestamps.push(ts);
        }
    }

    let mut tool_breakdown: Vec<serde_json::Value> = tool_map
        .into_iter()
        .map(|(tool, (count, sum_ms))| {
            let avg_ms = if count > 0 {
                (sum_ms as f64 / count as f64).round() as i64
            } else {
                0
            };
            let share_pct = if sample_len > 0 {
                ((count as f64 / sample_len as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };
            json!({
                "tool": tool,
                "count": count,
                "share_pct": share_pct,
                "avg_latency_ms": avg_ms,
            })
        })
        .collect();
    tool_breakdown.sort_by(|a, b| {
        b["count"]
            .as_u64()
            .unwrap_or(0)
            .cmp(&a["count"].as_u64().unwrap_or(0))
    });

    let mut source_breakdown: Vec<serde_json::Value> = source_map
        .into_iter()
        .map(|(source, count)| {
            let share_pct = if sample_len > 0 {
                ((count as f64 / sample_len as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };
            json!({
                "source": source,
                "count": count,
                "share_pct": share_pct,
            })
        })
        .collect();
    source_breakdown.sort_by(|a, b| {
        b["count"]
            .as_u64()
            .unwrap_or(0)
            .cmp(&a["count"].as_u64().unwrap_or(0))
    });

    let mut top_details: Vec<(String, u64)> = detail_map.into_iter().collect();
    top_details.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let top_details: Vec<serde_json::Value> = top_details
        .into_iter()
        .take(6)
        .map(|(label, count)| json!({ "label": label, "count": count }))
        .collect();

    json!({
        "total_calls": total_count,
        "success_rate": success_rate,
        "failed_calls": failed_count,
        "p50_latency_ms": p50_latency_ms,
        "p95_latency_ms": p95_latency_ms,
        "tool_breakdown": tool_breakdown,
        "source_breakdown": source_breakdown,
        "top_details": top_details,
        "timestamps": timestamps,
    })
}

pub async fn create_organization(
    Authenticated(mut user): Authenticated<User>,
    session: Session,
    Valid(input): Valid<CreateOrganizationInput>,
) -> laravel::Result<Redirect> {
    let name = input.name.trim().to_string();
    let slug = format!(
        "{}-{}",
        workos::slugify(&name),
        &uuid::Uuid::new_v4().simple().to_string()[..6]
    );

    let cfg = WorkOsConfig::from_env();
    let (workos_org_id, workos_membership_id) =
        if cfg.is_configured() && user.workos_user_id.is_some() {
            match workos::create_remote_organization(
                &cfg,
                &name,
                user.workos_user_id.as_deref().unwrap_or(""),
            )
            .await
            {
                Ok((oid, mid)) => (Some(oid), mid),
                Err(e) => {
                    tracing::warn!(error = %e, "failed to mirror organization in WorkOS");
                    (None, None)
                }
            }
        } else {
            (None, None)
        };

    let org = create!(Organization {
        workos_org_id,
        name: name.clone(),
        slug,
    })
    .await?;

    create!(OrganizationMembership {
        organization_id: org.id,
        user_id: user.id,
        role: "owner".to_string(),
        workos_membership_id,
    })
    .await?;

    update!(user {
        current_organization_id: Some(org.id as i64),
    })
    .await?;

    session.flash("status", format!("Organización \"{name}\" creada y seleccionada."));
    Ok(Redirect::to("/dashboard"))
}

pub async fn switch_organization(
    Authenticated(mut user): Authenticated<User>,
    Params(org_id): Params<u64>,
) -> laravel::Result<Redirect> {
    let membership = OrganizationMembership::query()
        .filter(
            OrganizationMembership::user_id.eq(user.id)
                & OrganizationMembership::organization_id.eq(org_id),
        )
        .first()
        .await?;

    if membership.is_none() {
        laravel::abort!(404);
    }

    update!(user {
        current_organization_id: Some(org_id as i64),
    })
    .await?;

    Ok(Redirect::to("/dashboard"))
}

pub async fn create_api_key(
    Authenticated(user): Authenticated<User>,
    session: Session,
    Valid(input): Valid<CreateApiKeyInput>,
) -> laravel::Result<Redirect> {
    let preferred = user.current_organization_id;
    let user = ensure_personal_organization(user, preferred).await?;
    let org_id = user.current_organization_id.unwrap_or(0) as u64;

    let (secret, prefix, hash) = workos::generate_api_key();

    create!(ApiKey {
        organization_id: org_id,
        user_id: user.id,
        name: input.name.trim().to_string(),
        key_prefix: prefix,
        key_hash: hash,
    })
    .await?;

    session.put("new_api_key", &secret);
    session.flash("status", "API key creada. Cópiala ahora: no volverá a mostrarse.");
    Ok(Redirect::to("/dashboard"))
}

pub async fn revoke_api_key(
    Authenticated(user): Authenticated<User>,
    session: Session,
    Params(key_id): Params<u64>,
) -> laravel::Result<Redirect> {
    let Some(mut key) = ApiKey::query().find(key_id).await? else {
        laravel::abort!(404);
    };

    // Strict cross-tenant isolation: user must belong to the key's organization
    let membership = OrganizationMembership::query()
        .filter(
            OrganizationMembership::user_id.eq(user.id)
                & OrganizationMembership::organization_id.eq(key.organization_id),
        )
        .first()
        .await?;

    if membership.is_none() {
        laravel::abort!(404);
    }

    update!(key {
        revoked_at: Some(laravel::now()),
    })
    .await?;

    session.flash("status", "API key revocada.");
    Ok(Redirect::to("/dashboard"))
}
