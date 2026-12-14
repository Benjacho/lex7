use laravel::inertia::{self, Page, props};

use crate::services::lex7;

pub async fn index() -> Page {
    let meta = lex7::snapshot_meta_value();
    let eval_lb = lex7::load_leaderboard("eval-leaderboard.json");
    let dev_lb = lex7::load_leaderboard("dev-leaderboard.json");
    let sha256_sums = lex7::load_sha256_sums();

    inertia::render(
        "Index",
        props! {
            meta => meta,
            evalLeaderboard => eval_lb,
            devLeaderboard => dev_lb,
            sha256Sums => sha256_sums,
        },
    )
}
