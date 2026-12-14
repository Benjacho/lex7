use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("mcp_usage_logs", |table| {
            table.string("detail").nullable();
        })
        .await
}
