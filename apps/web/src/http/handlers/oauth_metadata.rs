use laravel::prelude::*;

use crate::services::workos::{ProtectedResourceMetadata, WorkOsConfig};

/// RFC 9728 OAuth 2.0 Protected Resource Metadata for Claude.ai, Claude Desktop, and ChatGPT
/// remote MCP connector auto-discovery backed by WorkOS AuthKit.
pub async fn protected_resource() -> Json<ProtectedResourceMetadata> {
    let cfg = WorkOsConfig::from_env();
    let authorization_servers = if cfg.authkit_domain.is_empty() {
        vec![]
    } else {
        vec![cfg.authkit_domain]
    };

    Json(ProtectedResourceMetadata {
        resource: cfg.mcp_resource_url,
        authorization_servers,
        bearer_methods_supported: vec!["header"],
        scopes_supported: vec!["openid", "profile", "email"],
    })
}
