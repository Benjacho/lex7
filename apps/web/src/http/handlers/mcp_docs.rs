use laravel::inertia::{self, Page, props};

use crate::services::{lex7, workos::WorkOsConfig};

pub async fn show() -> Page {
    let meta = lex7::snapshot_meta_value();
    let cfg = WorkOsConfig::from_env();
    let sample_norms = lex7::open_store()
        .and_then(|s| Ok(s.all_norms()?))
        .map(|list| list.into_iter().take(24).collect::<Vec<_>>())
        .unwrap_or_default();

    inertia::render(
        "Mcp",
        props! {
            meta => meta,
            sampleNorms => sample_norms,
            mcpUrl => cfg.mcp_resource_url,
        },
    )
}
