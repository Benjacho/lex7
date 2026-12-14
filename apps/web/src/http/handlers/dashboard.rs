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

    let recent_usage = McpUsageLog::query()
        .filter(
            McpUsageLog::organization_id.eq(Some(active_org_id as i64))
                & McpUsageLog::tool_name.is_not_null(),
        )
        .order_by(McpUsageLog::id.desc())
        .limit(15)
        .get()
        .await?;

    let total_usage_count = McpUsageLog::query()
        .filter(
            McpUsageLog::organization_id.eq(Some(active_org_id as i64))
                & McpUsageLog::tool_name.is_not_null(),
        )
        .count()
        .await
        .unwrap_or(recent_usage.len() as u64);

    let new_api_key: Option<String> = session.pull("new_api_key");
    let cfg = WorkOsConfig::from_env();

    Ok(inertia::render(
        "Dashboard",
        props! {
            activeOrganization => active_org,
            organizations => organizations,
            members => members,
            apiKeys => api_keys,
            recentUsage => recent_usage,
            totalUsageCount => total_usage_count,
            newApiKey => new_api_key,
            mcpUrl => cfg.mcp_resource_url.clone(),
            workosConfigured => cfg.is_configured(),
            mcpAuthRequired => cfg.mcp_auth_required,
        },
    ))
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
