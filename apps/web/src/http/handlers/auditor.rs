use laravel::inertia::{self, Page, props};

use crate::services::lex7;

pub async fn show() -> Page {
    let meta = lex7::snapshot_meta_value();
    inertia::render("Auditor", props! { meta => meta })
}
