use laravel::testing::prelude::*;
use app::models::{ApiKey, McpUsageLog, Organization, OrganizationMembership, User};
use app::services::workos;

#[laravel::test]
async fn oauth_protected_resource_metadata_endpoints_conform_to_rfc_9728(app: Application) {
    app.get("/.well-known/oauth-protected-resource")
        .await
        .assert_ok()
        .assert_json_path("bearer_methods_supported.0", "header");

    app.get("/.well-known/oauth-protected-resource/api/mcp")
        .await
        .assert_ok()
        .assert_json_path("bearer_methods_supported.0", "header");
}

#[laravel::test]
async fn guest_is_redirected_from_dashboard_to_login(app: Application) {
    app.get("/login").await.assert_ok();
    app.get("/dashboard").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn multitenant_organizations_api_keys_mcp_auth_and_isolation(
    app: Application,
) -> laravel::Result<()> {
    // 1. User A signs in via local dev login and automatically gets a personal organization
    let login_res = app
        .post("/auth/dev-login")
        .form([
            ("name", "Estudio Alfa"),
            ("email", "alfa@estudio.pe"),
        ])
        .await;
    login_res.assert_redirect_to("/dashboard");
    login_res.assert_authenticated();

    let user_a = User::query()
        .filter(User::email.eq("alfa@estudio.pe".to_string()))
        .first()
        .await?
        .expect("user A created");

    let first_org_id = user_a
        .current_organization_id
        .expect("default personal org assigned") as u64;

    app.get("/dashboard").acting_as(&user_a).await.assert_ok();

    // 2. User A creates a second organization (many-to-many User <-> Organization)
    app.post("/organizations")
        .acting_as(&user_a)
        .form([("name", "Área Tributaria")])
        .await
        .assert_redirect_to("/dashboard");

    let user_a = User::query().find(user_a.id).await?.expect("reloaded user A");
    let second_org_id = user_a.current_organization_id.expect("switched to new org") as u64;
    assert_ne!(first_org_id, second_org_id);

    let memberships_a = OrganizationMembership::query()
        .filter(OrganizationMembership::user_id.eq(user_a.id))
        .get()
        .await?;
    assert_eq!(memberships_a.len(), 2);

    // 3. Switch back to first organization
    app.post(&format!("/organizations/{first_org_id}/switch"))
        .acting_as(&user_a)
        .await
        .assert_redirect_to("/dashboard");

    let user_a = User::query().find(user_a.id).await?.expect("reloaded user A");
    assert_eq!(user_a.current_organization_id, Some(first_org_id as i64));

    // 4. Create an org-scoped API key
    let key_res = app
        .post("/api-keys")
        .acting_as(&user_a)
        .form([("name", "Cursor Litigios")])
        .await;
    key_res.assert_redirect_to("/dashboard");
    key_res.assert_session_present("new_api_key");

    let keys = ApiKey::query()
        .filter(ApiKey::organization_id.eq(first_org_id))
        .get()
        .await?;
    assert_eq!(keys.len(), 1);
    let created_key = &keys[0];
    assert!(created_key.key_prefix.starts_with("lex7_"));

    // Create a known raw key directly to verify end-to-end Bearer MCP auth & telemetry
    let (raw_secret, prefix, hash) = workos::generate_api_key();
    let api_key = laravel::model::create!(ApiKey {
        organization_id: first_org_id,
        user_id: user_a.id,
        name: "MCP Test Key".to_string(),
        key_prefix: prefix,
        key_hash: hash,
    })
    .await?;

    // 5. Call POST /api/mcp with Bearer lex7_... key -> succeeds and records org telemetry
    app.post("/api/mcp")
        .header("authorization", &format!("Bearer {raw_secret}"))
        .json(json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {
                "name": "get_article",
                "arguments": { "law": "LEY-29733", "article": "40" }
            }
        }))
        .await
        .assert_ok()
        .assert_json_path("result.isError", false);

    let logs = McpUsageLog::query()
        .filter(McpUsageLog::organization_id.eq(Some(first_org_id as i64)))
        .get()
        .await?;
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].auth_kind, "api_key");
    assert_eq!(logs[0].tool_name.as_deref(), Some("get_article"));
    assert_eq!(logs[0].detail.as_deref(), Some("LEY-29733 · Art. 40"));
    assert!(logs[0].ok);

    // 6. Strict cross-tenant isolation: User B cannot switch into or revoke User A's resources
    app.post("/auth/dev-login")
        .form([
            ("name", "Estudio Beta"),
            ("email", "beta@estudio.pe"),
        ])
        .await
        .assert_redirect_to("/dashboard");

    let user_b = User::query()
        .filter(User::email.eq("beta@estudio.pe".to_string()))
        .first()
        .await?
        .expect("user B created");

    app.post(&format!("/organizations/{first_org_id}/switch"))
        .acting_as(&user_b)
        .await
        .assert_not_found();

    app.delete(&format!("/api-keys/{}", api_key.id))
        .acting_as(&user_b)
        .await
        .assert_not_found();

    // 7. User A revokes the key -> subsequent MCP calls return 401 + RFC 9728 WWW-Authenticate
    app.delete(&format!("/api-keys/{}", api_key.id))
        .acting_as(&user_a)
        .await
        .assert_redirect_to("/dashboard");

    let unauth = app
        .post("/api/mcp")
        .header("authorization", &format!("Bearer {raw_secret}"))
        .json(json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/list"
        }))
        .await;
    unauth.assert_unauthorized();
    unauth.assert_header_present("www-authenticate");

    // Verify organization row persisted cleanly
    let org_row = Organization::query().find(first_org_id).await?;
    assert!(org_row.is_some());

    Ok(())
}
