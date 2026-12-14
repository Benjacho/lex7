use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{Organization, User};

#[model]
pub struct ApiKey {
    pub id: u64,
    pub organization_id: u64,
    pub user_id: u64,
    pub name: String,
    pub key_prefix: String,
    #[serde(skip)]
    pub key_hash: String,
    pub last_used_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[model(table = "mcp_usage_logs")]
pub struct McpUsageLog {
    pub id: u64,
    pub organization_id: Option<i64>,
    pub user_id: Option<i64>,
    #[default]
    pub auth_kind: String,
    pub method: String,
    pub tool_name: Option<String>,
    pub detail: Option<String>,
    #[default]
    pub latency_ms: i64,
    #[default]
    pub ok: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
