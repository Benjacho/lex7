use std::collections::HashMap;
use std::env;
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};

use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub struct WorkOsConfig {
    pub api_key: String,
    pub client_id: String,
    pub authkit_domain: String,
    pub redirect_uri: String,
    pub app_url: String,
    pub mcp_resource_url: String,
    pub mcp_auth_required: bool,
}

impl WorkOsConfig {
    pub fn from_env() -> Self {
        let app_url = env::var("APP_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:8000".to_string())
            .trim_end_matches('/')
            .to_string();
        let authkit_domain = env::var("WORKOS_AUTHKIT_DOMAIN")
            .unwrap_or_default()
            .trim_end_matches('/')
            .to_string();
        let redirect_uri = env::var("WORKOS_REDIRECT_URI")
            .unwrap_or_else(|_| format!("{app_url}/auth/callback"));
        let mcp_resource_url = env::var("MCP_RESOURCE_URL")
            .unwrap_or_else(|_| format!("{app_url}/api/mcp"));
        let mcp_auth_required = env::var("MCP_AUTH_REQUIRED")
            .map(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);

        Self {
            api_key: env::var("WORKOS_API_KEY").unwrap_or_default(),
            client_id: env::var("WORKOS_CLIENT_ID").unwrap_or_default(),
            authkit_domain,
            redirect_uri,
            app_url,
            mcp_resource_url,
            mcp_auth_required,
        }
    }

    pub fn is_configured(&self) -> bool {
        !self.api_key.is_empty() && !self.client_id.is_empty()
    }

    pub fn resource_metadata_url(&self) -> String {
        format!("{}/.well-known/oauth-protected-resource", self.app_url)
    }

    pub fn authorize_url(&self, state: &str) -> String {
        let redirect = url_encode(&self.redirect_uri);
        let client_id = url_encode(&self.client_id);
        let state_enc = url_encode(state);
        format!(
            "https://api.workos.com/user_management/authorize?client_id={client_id}&redirect_uri={redirect}&response_type=code&provider=authkit&state={state_enc}"
        )
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorkOsUser {
    pub id: String,
    pub email: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub profile_picture_url: Option<String>,
}

impl WorkOsUser {
    pub fn display_name(&self) -> String {
        let joined = [
            self.first_name.as_deref().unwrap_or("").trim(),
            self.last_name.as_deref().unwrap_or("").trim(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
        if joined.is_empty() {
            self.email
                .split('@')
                .next()
                .unwrap_or("Usuario")
                .to_string()
        } else {
            joined
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct WorkOsAuthResponse {
    pub user: WorkOsUser,
    pub organization_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct WorkOsMembershipItem {
    pub id: String,
    pub organization_id: String,
    pub user_id: String,
    pub role: Option<WorkOsRole>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct WorkOsRole {
    pub slug: String,
}

#[derive(Debug, Deserialize)]
struct WorkOsListResponse<T> {
    data: Vec<T>,
}

#[derive(Debug, Deserialize)]
pub struct WorkOsOrganization {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct VerifiedJwt {
    pub sub: String,
    pub org_id: Option<String>,
    pub email: Option<String>,
}

#[derive(Debug, Deserialize)]
struct JwtClaims {
    sub: String,
    #[serde(default)]
    org_id: Option<String>,
    #[serde(default)]
    email: Option<String>,
}

#[derive(Debug, Deserialize)]
struct JwksDocument {
    keys: Vec<JwkEntry>,
}

#[derive(Debug, Clone, Deserialize)]
struct JwkEntry {
    kid: Option<String>,
    kty: String,
    n: Option<String>,
    e: Option<String>,
}

struct CachedJwks {
    fetched_at: Instant,
    keys_by_kid: HashMap<String, JwkEntry>,
    first_key: Option<JwkEntry>,
}

static JWKS_CACHE: OnceLock<RwLock<HashMap<String, CachedJwks>>> = OnceLock::new();

pub async fn exchange_code(cfg: &WorkOsConfig, code: &str) -> Result<WorkOsAuthResponse, String> {
    let client = Client::new();
    let resp = client
        .post("https://api.workos.com/user_management/authenticate")
        .json(&serde_json::json!({
            "client_id": cfg.client_id,
            "client_secret": cfg.api_key,
            "grant_type": "authorization_code",
            "code": code,
        }))
        .send()
        .await
        .map_err(|e| format!("workos authenticate request failed: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("workos authenticate error {status}: {body}"));
    }

    resp.json::<WorkOsAuthResponse>()
        .await
        .map_err(|e| format!("invalid workos auth response: {e}"))
}

pub async fn list_user_memberships(
    cfg: &WorkOsConfig,
    workos_user_id: &str,
) -> Result<Vec<(WorkOsMembershipItem, Option<WorkOsOrganization>)>, String> {
    let client = Client::new();
    let url = format!(
        "https://api.workos.com/user_management/organization_memberships?user_id={}",
        url_encode(workos_user_id)
    );
    let resp = client
        .get(&url)
        .bearer_auth(&cfg.api_key)
        .send()
        .await
        .map_err(|e| format!("workos memberships failed: {e}"))?;

    if !resp.status().is_success() {
        return Ok(Vec::new());
    }

    let list: WorkOsListResponse<WorkOsMembershipItem> = resp
        .json()
        .await
        .map_err(|e| format!("invalid memberships json: {e}"))?;

    let mut out = Vec::with_capacity(list.data.len());
    for m in list.data {
        if m.status.as_deref() == Some("inactive") {
            continue;
        }
        let org = fetch_organization(cfg, &m.organization_id).await.ok();
        out.push((m, org));
    }
    Ok(out)
}

pub async fn fetch_organization(
    cfg: &WorkOsConfig,
    workos_org_id: &str,
) -> Result<WorkOsOrganization, String> {
    let client = Client::new();
    let resp = client
        .get(format!("https://api.workos.com/organizations/{workos_org_id}"))
        .bearer_auth(&cfg.api_key)
        .send()
        .await
        .map_err(|e| format!("workos org fetch failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("workos org fetch status {}", resp.status()));
    }

    resp.json::<WorkOsOrganization>()
        .await
        .map_err(|e| format!("invalid org json: {e}"))
}

pub async fn create_remote_organization(
    cfg: &WorkOsConfig,
    name: &str,
    workos_user_id: &str,
) -> Result<(String, Option<String>), String> {
    let client = Client::new();
    let org_resp = client
        .post("https://api.workos.com/organizations")
        .bearer_auth(&cfg.api_key)
        .json(&serde_json::json!({ "name": name }))
        .send()
        .await
        .map_err(|e| format!("workos create org failed: {e}"))?;

    if !org_resp.status().is_success() {
        return Err(format!("workos create org status {}", org_resp.status()));
    }
    let org: WorkOsOrganization = org_resp
        .json()
        .await
        .map_err(|e| format!("invalid created org json: {e}"))?;

    let mem_resp = client
        .post("https://api.workos.com/user_management/organization_memberships")
        .bearer_auth(&cfg.api_key)
        .json(&serde_json::json!({
            "organization_id": org.id,
            "user_id": workos_user_id,
            "role_slug": "admin",
        }))
        .send()
        .await
        .ok();

    let membership_id = if let Some(r) = mem_resp {
        r.json::<WorkOsMembershipItem>().await.ok().map(|m| m.id)
    } else {
        None
    };

    Ok((org.id, membership_id))
}

/// Verify a WorkOS AuthKit OAuth 2.1 RS256 access token against `{authkit_domain}/oauth2/jwks`.
pub async fn verify_mcp_jwt(cfg: &WorkOsConfig, token: &str) -> Result<VerifiedJwt, String> {
    if cfg.authkit_domain.is_empty() {
        return Err("WORKOS_AUTHKIT_DOMAIN is not configured".to_string());
    }

    let header = decode_header(token).map_err(|e| format!("invalid jwt header: {e}"))?;
    let jwk = load_jwk(&cfg.authkit_domain, header.kid.as_deref()).await?;
    let (Some(n), Some(e)) = (jwk.n.as_deref(), jwk.e.as_deref()) else {
        return Err("jwk missing RSA components".to_string());
    };
    let decoding_key =
        DecodingKey::from_rsa_components(n, e).map_err(|err| format!("invalid jwk: {err}"))?;

    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&[cfg.authkit_domain.as_str()]);
    // Accept the configured MCP resource indicator as audience when present
    if !cfg.mcp_resource_url.is_empty() {
        validation.set_audience(&[cfg.mcp_resource_url.as_str()]);
    } else {
        validation.validate_aud = false;
    }

    let data = decode::<JwtClaims>(token, &decoding_key, &validation)
        .map_err(|err| format!("jwt verification failed: {err}"))?;

    Ok(VerifiedJwt {
        sub: data.claims.sub,
        org_id: data.claims.org_id,
        email: data.claims.email,
    })
}

async fn load_jwk(authkit_domain: &str, kid: Option<&str>) -> Result<JwkEntry, String> {
    let cache = JWKS_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    let ttl = Duration::from_secs(300);

    if let Ok(guard) = cache.read() {
        if let Some(entry) = guard.get(authkit_domain) {
            if entry.fetched_at.elapsed() < ttl {
                if let Some(k) = kid.and_then(|id| entry.keys_by_kid.get(id)) {
                    return Ok(k.clone());
                }
                if kid.is_none() {
                    if let Some(first) = &entry.first_key {
                        return Ok(first.clone());
                    }
                }
            }
        }
    }

    let jwks_url = format!("{authkit_domain}/oauth2/jwks");
    let doc: JwksDocument = Client::new()
        .get(&jwks_url)
        .send()
        .await
        .map_err(|e| format!("failed to fetch JWKS {jwks_url}: {e}"))?
        .json()
        .await
        .map_err(|e| format!("invalid JWKS json: {e}"))?;

    let mut by_kid = HashMap::new();
    let mut first = None;
    for k in doc.keys {
        if k.kty != "RSA" {
            continue;
        }
        if first.is_none() {
            first = Some(k.clone());
        }
        if let Some(ref id) = k.kid {
            by_kid.insert(id.clone(), k);
        }
    }

    let chosen = kid
        .and_then(|id| by_kid.get(id).cloned())
        .or_else(|| first.clone())
        .ok_or_else(|| "no matching RSA key in WorkOS JWKS".to_string())?;

    if let Ok(mut guard) = cache.write() {
        guard.insert(
            authkit_domain.to_string(),
            CachedJwks {
                fetched_at: Instant::now(),
                keys_by_kid: by_kid,
                first_key: first,
            },
        );
    }

    Ok(chosen)
}

pub fn generate_api_key() -> (String, String, String) {
    let raw_secret = format!(
        "lex7_{}{}",
        uuid::Uuid::new_v4().simple(),
        &uuid::Uuid::new_v4().simple().to_string()[..12]
    );
    let prefix = raw_secret.chars().take(13).collect::<String>();
    let hash = sha256_hex(&raw_secret);
    (raw_secret, prefix, hash)
}

pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn slugify(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_dash = true;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        format!("org-{}", &uuid::Uuid::new_v4().simple().to_string()[..8])
    } else {
        trimmed.to_string()
    }
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

#[derive(Debug, Serialize)]
pub struct ProtectedResourceMetadata {
    pub resource: String,
    pub authorization_servers: Vec<String>,
    pub bearer_methods_supported: Vec<&'static str>,
    pub scopes_supported: Vec<&'static str>,
}
