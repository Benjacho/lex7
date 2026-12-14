use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("workos_user_id").nullable().unique();
            table.string("avatar_url").nullable();
            table.big_integer("current_organization_id").nullable();
        })
        .await?;

    tx.schema()
        .create("organizations", |table| {
            table.id();
            table.string("workos_org_id").nullable().unique();
            table.string("name");
            table.string("slug").unique();
            table.string("plan").default("free");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("organization_memberships", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("user_id")
                .constrained()
                .cascade_on_delete();
            table.string("role").default("member");
            table.string("workos_membership_id").nullable().unique();
            table.timestamps();

            table.unique(["organization_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .create("api_keys", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("user_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.string("key_prefix");
            table.string("key_hash").unique();
            table.timestamp("last_used_at").nullable();
            table.timestamp("revoked_at").nullable();
            table.timestamps();

            table.index(["organization_id", "revoked_at"]);
        })
        .await?;

    tx.schema()
        .create("mcp_usage_logs", |table| {
            table.id();
            table.big_integer("organization_id").nullable().index();
            table.big_integer("user_id").nullable().index();
            table.string("auth_kind").default("public");
            table.string("method");
            table.string("tool_name").nullable();
            table.big_integer("latency_ms").default(0);
            table.boolean("ok").default(true);
            table.timestamps();
        })
        .await
}
