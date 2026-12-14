use laravel::inertia::{self, Page, props};

use crate::services::lex7;

pub async fn show() -> Page {
    let meta = lex7::snapshot_meta_value();
    let eval_lb = lex7::load_leaderboard("eval-leaderboard.json");
    let dev_lb = lex7::load_leaderboard("dev-leaderboard.json");

    inertia::render(
        "Welcome",
        props! {
            meta => meta,
            evalLeaderboard => eval_lb,
            devLeaderboard => dev_lb,
        },
    )
}
