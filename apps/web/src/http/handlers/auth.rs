use laravel::auth::Auth;
use laravel::config::app::Environment;
use laravel::inertia::{self, Inertia, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{Organization, OrganizationMembership, User};
use crate::services::workos::{self, WorkOsConfig};

#[laravel::query]
pub struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct DevLoginInput {
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    pub email: String,
    #[validate(required, max_length(120))]
    pub name: String,
}

#[laravel::auth::page(login)]
pub async fn show_login() -> Page {
    let cfg = WorkOsConfig::from_env();
    let is_dev_env = matches!(
        laravel::config().app.env,
        Environment::Local | Environment::Testing
    );

    inertia::render(
        "Login",
        props! {
            workosConfigured => cfg.is_configured(),
            devLoginEnabled => is_dev_env && !cfg.is_configured(),
        },
    )
}

pub async fn redirect_to_workos(session: Session) -> laravel::Result<Redirect> {
    let cfg = WorkOsConfig::from_env();
    if !cfg.is_configured() {
        session.flash(
            "status",
            "Configura WORKOS_API_KEY y WORKOS_CLIENT_ID en .env para activar WorkOS AuthKit.",
        );
        return Ok(Redirect::to("/login"));
    }

    let state = uuid::Uuid::new_v4().to_string();
    session.put("workos_oauth_state", &state);
    Ok(Redirect::to(cfg.authorize_url(&state)))
}

pub async fn callback(
    auth: Auth<User>,
    session: Session,
    Query(query): Query<CallbackQuery>,
) -> laravel::Result<Redirect> {
    if let Some(err) = query.error {
        session.flash("status", format!("Inicio de sesión cancelado: {err}"));
        return Ok(Redirect::to("/login"));
    }

    let expected_state: Option<String> = session.pull("workos_oauth_state");
    let (Some(code), Some(state)) = (query.code, query.state) else {
        session.flash("status", "Respuesta OAuth incompleta de WorkOS.");
        return Ok(Redirect::to("/login"));
    };

    if expected_state.as_deref() != Some(state.as_str()) {
        session.flash("status", "Sesión OAuth expirada. Intenta iniciar sesión nuevamente.");
        return Ok(Redirect::to("/login"));
    }

    let cfg = WorkOsConfig::from_env();
    let auth_resp = match workos::exchange_code(&cfg, &code).await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error = %e, "workos callback exchange failed");
            session.flash("status", "No se pudo validar tu sesión con WorkOS.");
            return Ok(Redirect::to("/login"));
        }
    };

    let email = auth_resp.user.email.trim().to_lowercase();
    let name = auth_resp.user.display_name();
    let workos_uid = auth_resp.user.id.clone();
    let avatar = auth_resp.user.profile_picture_url.clone();

    let existing = User::query()
        .filter(User::workos_user_id.eq(Some(workos_uid.clone())))
        .first()
        .await?;

    let existing = match existing {
        Some(u) => Some(u),
        None => User::query().filter(User::email.eq(email.clone())).first().await?,
    };

    let user = match existing {
        Some(mut u) => {
            update!(u {
                name: name.clone(),
                workos_user_id: Some(workos_uid.clone()),
                avatar_url: avatar.clone(),
            })
            .await?;
            u
        }
        None => {
            create!(User {
                name: name.clone(),
                email: email.clone(),
                email_verified_at: Some(laravel::now()),
                workos_user_id: Some(workos_uid.clone()),
                avatar_url: avatar.clone(),
                password: uuid::Uuid::new_v4().to_string(),
            })
            .await?
        }
    };

    // Sync many-to-many organizations & memberships from WorkOS
    let remote_memberships = workos::list_user_memberships(&cfg, &workos_uid)
        .await
        .unwrap_or_default();

    let mut active_org_id: Option<i64> = user.current_organization_id;

    for (m, remote_org) in remote_memberships {
        let org_name = remote_org
            .as_ref()
            .map(|o| o.name.clone())
            .unwrap_or_else(|| format!("Organización {}", &m.organization_id));

        let org = match Organization::query()
            .filter(Organization::workos_org_id.eq(Some(m.organization_id.clone())))
            .first()
            .await?
        {
            Some(o) => o,
            None => {
                let slug = format!(
                    "{}-{}",
                    workos::slugify(&org_name),
                    &uuid::Uuid::new_v4().simple().to_string()[..6]
                );
                create!(Organization {
                    workos_org_id: Some(m.organization_id.clone()),
                    name: org_name,
                    slug,
                })
                .await?
            }
        };

        let has_mem = OrganizationMembership::query()
            .filter(
                OrganizationMembership::organization_id.eq(org.id)
                    & OrganizationMembership::user_id.eq(user.id),
            )
            .first()
            .await?;

        if has_mem.is_none() {
            let role = m
                .role
                .map(|r| r.slug)
                .unwrap_or_else(|| "member".to_string());
            let _ = create!(OrganizationMembership {
                organization_id: org.id,
                user_id: user.id,
                role,
                workos_membership_id: Some(m.id),
            })
            .await;
        }

        if auth_resp.organization_id.as_deref() == Some(m.organization_id.as_str())
            || active_org_id.is_none()
        {
            active_org_id = Some(org.id as i64);
        }
    }

    let user = ensure_personal_organization(user, active_org_id).await?;
    auth.login(&user).remember(true).await?;

    Ok(Redirect::to("/dashboard"))
}

/// Local-only convenience sign-in when WorkOS credentials are not yet configured in `.env`.
pub async fn dev_login(
    auth: Auth<User>,
    Valid(input): Valid<DevLoginInput>,
) -> laravel::Result<Redirect> {
    let cfg = WorkOsConfig::from_env();
    let is_dev_env = matches!(
        laravel::config().app.env,
        Environment::Local | Environment::Testing
    );
    if cfg.is_configured() || !is_dev_env {
        laravel::abort!(404);
    }

    let user = match User::query()
        .filter(User::email.eq(input.email.clone()))
        .first()
        .await?
    {
        Some(u) => u,
        None => {
            create!(User {
                name: input.name.clone(),
                email: input.email.clone(),
                email_verified_at: Some(laravel::now()),
                password: uuid::Uuid::new_v4().to_string(),
            })
            .await?
        }
    };

    let preferred = user.current_organization_id;
    let user = ensure_personal_organization(user, preferred).await?;
    auth.login(&user).remember(true).await?;

    Ok(Redirect::to("/dashboard"))
}

pub async fn logout(auth: Auth<User>, inertia: Inertia) -> laravel::Result<Redirect> {
    auth.logout().await?;
    inertia.clear_history();
    Ok(Redirect::to("/"))
}

pub async fn ensure_personal_organization(
    mut user: User,
    preferred_org_id: Option<i64>,
) -> laravel::Result<User> {
    let existing = OrganizationMembership::query()
        .filter(OrganizationMembership::user_id.eq(user.id))
        .first()
        .await?;

    let target_org_id = if let Some(pref) = preferred_org_id {
        let valid = OrganizationMembership::query()
            .filter(
                OrganizationMembership::user_id.eq(user.id)
                    & OrganizationMembership::organization_id.eq(pref as u64),
            )
            .first()
            .await?;
        if valid.is_some() {
            pref
        } else if let Some(m) = existing {
            m.organization_id as i64
        } else {
            create_default_org(&user).await? as i64
        }
    } else if let Some(m) = existing {
        m.organization_id as i64
    } else {
        create_default_org(&user).await? as i64
    };

    if user.current_organization_id == Some(target_org_id) {
        return Ok(user);
    }

    update!(user {
        current_organization_id: Some(target_org_id),
    })
    .await?;
    Ok(user)
}

async fn create_default_org(user: &User) -> laravel::Result<u64> {
    let org_name = format!("Estudio de {}", user.name);
    let slug = format!(
        "{}-{}",
        workos::slugify(&user.name),
        &uuid::Uuid::new_v4().simple().to_string()[..6]
    );
    let org = create!(Organization {
        name: org_name,
        slug,
    })
    .await?;

    create!(OrganizationMembership {
        organization_id: org.id,
        user_id: user.id,
        role: "owner".to_string(),
    })
    .await?;

    Ok(org.id)
}
