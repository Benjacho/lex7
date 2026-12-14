use laravel::prelude::*;

use crate::http::handlers::{auditor, benchmark, mcp_docs, welcome};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);
    route.get("/auditor", auditor::show);
    route.get("/index", benchmark::index);
    route.get("/mcp", mcp_docs::show);

    route.fallback(async || laravel::abort(404));
}
