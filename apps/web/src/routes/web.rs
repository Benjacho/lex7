use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{
    auditor, auth, benchmark, dashboard, mcp_docs, oauth_metadata, welcome,
};

pub fn routes(route: &mut Router) {
    // Public pages
    route.get("/", welcome::show);
    route.get("/auditor", auditor::show);
    route.get("/index", benchmark::index);
    route.get("/mcp", mcp_docs::show);

    // RFC 9728 OAuth 2.0 Protected Resource Metadata for Claude & ChatGPT remote MCP discovery
    route.get(
        "/.well-known/oauth-protected-resource",
        oauth_metadata::protected_resource,
    );
    route.get(
        "/.well-known/oauth-protected-resource/api/mcp",
        oauth_metadata::protected_resource,
    );

    // WorkOS AuthKit & local dev auth routes
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", auth::show_login);
        route.get("/auth/workos", auth::redirect_to_workos);
        route.post("/auth/dev-login", auth::dev_login);
    });
    route.get("/auth/callback", auth::callback);
    route.post("/logout", auth::logout);

    // Authenticated multitenant workspace (organizations many-to-many + API keys + MCP telemetry)
    route.middleware(Authenticate).group(|route| {
        route.get("/dashboard", dashboard::show);
        route.post("/organizations", dashboard::create_organization);
        route.post("/organizations/{id}/switch", dashboard::switch_organization);
        route.post("/api-keys", dashboard::create_api_key);
        route.delete("/api-keys/{id}", dashboard::revoke_api_key);
    });

    route.fallback(async || laravel::abort(404));
}
