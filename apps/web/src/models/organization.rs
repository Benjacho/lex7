use laravel::model::{BelongsTo, BelongsToMany, HasMany, model};
use laravel::time::Timestamp;

use crate::models::{ApiKey, User};

#[model]
pub struct Organization {
    pub id: u64,
    pub workos_org_id: Option<String>,
    pub name: String,
    pub slug: String,
    #[default]
    pub plan: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many(table = "organization_memberships")]
    pub users: BelongsToMany<User>,

    #[has_many]
    pub memberships: HasMany<OrganizationMembership>,

    #[has_many]
    pub api_keys: HasMany<ApiKey>,
}

#[model(table = "organization_memberships")]
pub struct OrganizationMembership {
    pub id: u64,
    pub organization_id: u64,
    pub user_id: u64,
    #[default]
    pub role: String,
    pub workos_membership_id: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,

    #[belongs_to]
    pub user: BelongsTo<User>,
}
