mod openrouter;

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

use anyhow::{Result, bail};
use lex7_core::LexStore;
use lex7_core::bench::{
    BenchCase, ModelRunRecord, generate_v1_dataset, grade_record, load_cases, run_grader_selftest,
    summarize, write_cases,
};
use reqwest::Client;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        print_usage();
        return Ok(());
    };

    match cmd {
        "generate" => cmd_generate(&args[1..]),
        "selftest" => cmd_selftest(&args[1..]),
        "list" => cmd_list(&args[1..]),
        "run" => cmd_run(&args[1..]).await,
        "grade" => cmd_grade(&args[1..]),
        "report" => cmd_report(&args[1..]),
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => bail!("unknown subcommand '{other}'. Run `lex7-bench --help`."),
    }
}

fn print_usage() {
    eprintln!(
        "lex7-bench {} — Legal Peru AI Index Benchmark Runner & Deterministic Grader\n\n\
         USAGE:\n\
           lex7-bench generate --db <DB> --out-dir <DIR>\n\
           lex7-bench selftest --db <DB> --bench <BENCH.jsonl>\n\
           lex7-bench list     --bench <BENCH.jsonl>\n\
           lex7-bench run      --db <DB> --bench <BENCH.jsonl> --model <OPENROUTER_ID>\n\
                               --mode <raw|web_search|lex7_mcp|web_search+lex7_mcp>\n\
                               --out <RUNS.jsonl> [--limit N] [--max-cost-usd 2.0]\n\
                               [--max-tokens 900] [--max-tool-rounds 6]\n\
           lex7-bench grade    --db <DB> --bench <BENCH.jsonl> --runs <RUNS.jsonl>\n\
           lex7-bench report   --db <DB> --bench <BENCH.jsonl> --runs-dir <DIR> [--out <LEADERBOARD.json>]",
        env!("CARGO_PKG_VERSION")
    );
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].clone())
}

async fn cmd_run(args: &[String]) -> Result<()> {
    let api_key = env::var("OPENROUTER_API_KEY")
        .map_err(|_| anyhow::anyhow!("set OPENROUTER_API_KEY in your environment first"))?;
    let db_path = flag_value(args, "--db").unwrap_or_else(|| "data/lex7.sqlite".to_string());
    let bench_path = flag_value(args, "--bench")
        .unwrap_or_else(|| "data/bench/v1-dev.jsonl".to_string());
    let model = flag_value(args, "--model")
        .ok_or_else(|| anyhow::anyhow!("missing required --model <OPENROUTER_MODEL_ID>"))?;
    let mode = flag_value(args, "--mode").unwrap_or_else(|| "lex7_mcp".to_string());
    if !matches!(
        mode.as_str(),
        "raw" | "web_search" | "lex7_mcp" | "web_search+lex7_mcp"
    ) {
        bail!("invalid --mode '{mode}' (expected raw|web_search|lex7_mcp|web_search+lex7_mcp)");
    }

    let safe_model = model.replace(['/', ':'], "_");
    let out_path = PathBuf::from(
        flag_value(args, "--out")
            .unwrap_or_else(|| format!("data/bench/runs/{safe_model}__{mode}.jsonl")),
    );
    let limit: Option<usize> = flag_value(args, "--limit").and_then(|v| v.parse().ok());
    let max_cost_usd: f64 = flag_value(args, "--max-cost-usd")
        .and_then(|v| v.parse().ok())
        .unwrap_or(2.0);
    let max_tokens: u32 = flag_value(args, "--max-tokens")
        .and_then(|v| v.parse().ok())
        .unwrap_or(900);
    let max_tool_rounds: usize = flag_value(args, "--max-tool-rounds")
        .and_then(|v| v.parse().ok())
        .unwrap_or(6);

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }

    // Resume support: skip already completed (case_id, model, mode) entries so you never pay twice
    let mut done_ids: HashSet<String> = HashSet::new();
    let mut prior_cost = 0.0f64;
    if out_path.exists() {
        for line in BufReader::new(File::open(&out_path)?).lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            if let Ok(rec) = serde_json::from_str::<ModelRunRecord>(&line) {
                if rec.model == model && rec.mode == mode {
                    done_ids.insert(rec.case_id);
                    prior_cost += rec.cost_usd;
                }
            }
        }
    }

    let store = LexStore::open(&db_path)?;
    let mut cases = load_cases(&bench_path)?;
    if let Some(n) = limit {
        cases.truncate(n);
    }

    let cfg = openrouter::RunConfig {
        api_key,
        model: model.clone(),
        mode: mode.clone(),
        max_tokens,
        max_tool_rounds,
        temperature: 0.0,
    };
    let client = Client::new();

    let mut out_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&out_path)?;

    let mut spent_this_run = 0.0f64;
    let mut ran_count = 0usize;
    let mut passed_count = 0usize;

    eprintln!(
        "Running {} ({}) on {} cases [resume skipped: {}, budget cap: ${:.2}]",
        model,
        mode,
        cases.len(),
        done_ids.len(),
        max_cost_usd
    );

    for case in &cases {
        if done_ids.contains(&case.id) {
            continue;
        }
        if spent_this_run >= max_cost_usd {
            eprintln!(
                "BUDGET STOP: reached ${:.4} >= --max-cost-usd ${:.2}. Progress saved to {}.",
                spent_this_run,
                max_cost_usd,
                out_path.display()
            );
            break;
        }

        let rec = openrouter::run_case(&client, &store, &cfg, case).await?;
        let grade = grade_record(&store, case, &rec)?;
        writeln!(out_file, "{}", serde_json::to_string(&rec)?)?;
        out_file.flush()?;

        spent_this_run += rec.cost_usd;
        ran_count += 1;
        if grade.passed {
            passed_count += 1;
        }

        eprintln!(
            "  [{}] {} | tools={} | {}ms | ${:.5} | cits_err={} | {}",
            case.id,
            if grade.passed { "PASS" } else { "FAIL" },
            rec.tool_calls,
            rec.latency_ms,
            rec.cost_usd,
            grade.unprompted_citation_criticals,
            if grade.notes.is_empty() {
                "ok".to_string()
            } else {
                grade.notes.join("; ")
            }
        );
    }

    eprintln!(
        "Finished: ran={}, passed={}/{}, run_cost=${:.4}, total_file_cost=${:.4} -> {}",
        ran_count,
        passed_count,
        ran_count,
        spent_this_run,
        prior_cost + spent_this_run,
        out_path.display()
    );
    Ok(())
}

fn cmd_report(args: &[String]) -> Result<()> {
    let db_path = flag_value(args, "--db").unwrap_or_else(|| "data/lex7.sqlite".to_string());
    let bench_path = flag_value(args, "--bench")
        .unwrap_or_else(|| "data/bench/v1-dev.jsonl".to_string());
    let runs_dir = PathBuf::from(
        flag_value(args, "--runs-dir").unwrap_or_else(|| "data/bench/runs".to_string()),
    );
    let out_json = flag_value(args, "--out");

    let store = LexStore::open(&db_path)?;
    let cases = load_cases(&bench_path)?;
    let case_map: HashMap<String, BenchCase> =
        cases.into_iter().map(|c| (c.id.clone(), c)).collect();

    let mut grouped: HashMap<(String, String), Vec<_>> = HashMap::new();

    if runs_dir.exists() {
        for entry in fs::read_dir(&runs_dir)? {
            let path = entry?.path();
            if path.extension().and_then(|s| s.to_str()) != Some("jsonl") {
                continue;
            }
            for line in BufReader::new(File::open(&path)?).lines() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                let rec: ModelRunRecord = serde_json::from_str(&line)?;
                let Some(case) = case_map.get(&rec.case_id) else {
                    continue;
                };
                let grade = grade_record(&store, case, &rec)?;
                grouped
                    .entry((rec.model.clone(), rec.mode.clone()))
                    .or_default()
                    .push(grade);
            }
        }
    }

    let mut rows: Vec<_> = grouped
        .iter()
        .map(|((model, mode), grades)| summarize(model, mode, grades))
        .collect();
    rows.sort_by(|a, b| {
        b.pass_rate
            .partial_cmp(&a.pass_rate)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                a.cost_per_100_usd
                    .partial_cmp(&b.cost_per_100_usd)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    println!(
        "| Model | Mode | Total | SPIJ-Pure | Formal+Cong | OutOfIdx | Verbatim | FalseValid | CitErr | p50 | $/100q |"
    );
    println!("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
    let fmt_opt = |v: Option<f64>| {
        v.map(|x| format!("{:.1}%", x * 100.0))
            .unwrap_or_else(|| "-".into())
    };
    for r in &rows {
        println!(
            "| {} | {} | {:.1}% ({}/{}) | {} | {} | {} | {} | {} | {:.1}% | {:.1}s | ${:.2} |",
            r.model,
            r.mode,
            r.pass_rate * 100.0,
            r.passed_cases,
            r.total_cases,
            fmt_opt(r.spij_pure_pass_rate),
            fmt_opt(r.formal_congreso_pass_rate),
            fmt_opt(r.out_of_index_pass_rate),
            fmt_opt(r.avg_quote_fidelity),
            r.false_valid_total,
            r.citation_error_rate * 100.0,
            r.p50_latency_ms as f64 / 1000.0,
            r.cost_per_100_usd
        );
    }

    if let Some(out) = out_json {
        let payload = serde_json::json!({
            "benchmark": bench_path,
            "meta": store.meta()?,
            "rows": rows,
        });
        fs::write(&out, serde_json::to_string_pretty(&payload)?)?;
        eprintln!("Wrote leaderboard JSON to {out}");
    }
    Ok(())
}

fn cmd_generate(args: &[String]) -> Result<()> {
    let db_path = flag_value(args, "--db").unwrap_or_else(|| "data/lex7.sqlite".to_string());
    let out_dir = PathBuf::from(
        flag_value(args, "--out-dir").unwrap_or_else(|| "data/bench".to_string()),
    );

    let cases = generate_v1_dataset(&db_path)?;
    let dev: Vec<BenchCase> = cases.iter().filter(|c| c.split == "dev").cloned().collect();
    let eval: Vec<BenchCase> = cases.iter().filter(|c| c.split == "eval").cloned().collect();

    write_cases(out_dir.join("v1-all.jsonl"), &cases)?;
    write_cases(out_dir.join("v1-dev.jsonl"), &dev)?;
    write_cases(out_dir.join("v1-eval.jsonl"), &eval)?;

    let store = LexStore::open(&db_path)?;
    let (gold, bad) = run_grader_selftest(&store, &cases)?;
    if gold.passed_cases != gold.total_cases || bad.passed_cases != 0 {
        bail!(
            "grader selftest failed: gold={}/{}, hallucinated={}/{}",
            gold.passed_cases,
            gold.total_cases,
            bad.passed_cases,
            bad.total_cases
        );
    }

    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "generated": {
                "total": cases.len(),
                "dev": dev.len(),
                "eval": eval.len(),
                "out_dir": out_dir,
            },
            "selftest": {
                "gold_pass_rate": gold.pass_rate,
                "gold_passed": gold.passed_cases,
                "hallucinated_pass_rate": bad.pass_rate,
                "hallucinated_passed": bad.passed_cases,
                "hallucinated_false_valid_caught": bad.false_valid_total,
                "by_track": gold.by_track,
            }
        }))?
    );
    Ok(())
}

fn cmd_selftest(args: &[String]) -> Result<()> {
    let db_path = flag_value(args, "--db").unwrap_or_else(|| "data/lex7.sqlite".to_string());
    let bench_path = flag_value(args, "--bench")
        .unwrap_or_else(|| "data/bench/v1-all.jsonl".to_string());

    let store = LexStore::open(&db_path)?;
    let cases = load_cases(&bench_path)?;
    let (gold, bad) = run_grader_selftest(&store, &cases)?;

    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "gold": gold,
            "hallucinated": bad,
        }))?
    );

    if gold.passed_cases != gold.total_cases {
        bail!(
            "GOLD ORACLE FAILED: {}/{} passed",
            gold.passed_cases,
            gold.total_cases
        );
    }
    if bad.passed_cases != 0 {
        bail!(
            "MUTATION TEST FAILED: {}/{} hallucinated answers slipped through",
            bad.passed_cases,
            bad.total_cases
        );
    }
    Ok(())
}

fn cmd_list(args: &[String]) -> Result<()> {
    let bench_path = flag_value(args, "--bench")
        .unwrap_or_else(|| "data/bench/v1-all.jsonl".to_string());
    let cases = load_cases(&bench_path)?;
    println!("Loaded {} benchmark cases from {}:", cases.len(), bench_path);
    for c in cases {
        let first_line = c.prompt.lines().next().unwrap_or("");
        println!(
            "  [{}] ({} | {} | {}) {}",
            c.id, c.split, c.track, c.category, first_line
        );
    }
    Ok(())
}

fn cmd_grade(args: &[String]) -> Result<()> {
    let db_path = flag_value(args, "--db").unwrap_or_else(|| "data/lex7.sqlite".to_string());
    let bench_path = flag_value(args, "--bench")
        .unwrap_or_else(|| "data/bench/v1-all.jsonl".to_string());
    let runs_path = flag_value(args, "--runs")
        .ok_or_else(|| anyhow::anyhow!("missing required --runs <RUNS.jsonl>"))?;

    let store = LexStore::open(&db_path)?;
    let cases = load_cases(&bench_path)?;
    let case_map: HashMap<String, BenchCase> =
        cases.into_iter().map(|c| (c.id.clone(), c)).collect();

    let f = File::open(&runs_path)?;
    let mut grouped: HashMap<(String, String), Vec<_>> = HashMap::new();
    let mut all_grades = Vec::new();

    for line in BufReader::new(f).lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let rec: ModelRunRecord = serde_json::from_str(&line)?;
        let Some(case) = case_map.get(&rec.case_id) else {
            eprintln!("WARN: skipping unknown case_id '{}'", rec.case_id);
            continue;
        };
        let grade = grade_record(&store, case, &rec)?;
        grouped
            .entry((rec.model.clone(), rec.mode.clone()))
            .or_default()
            .push(grade.clone());
        all_grades.push(grade);
    }

    let mut rows: Vec<_> = grouped
        .iter()
        .map(|((model, mode), grades)| summarize(model, mode, grades))
        .collect();
    rows.sort_by(|a, b| {
        b.pass_rate
            .partial_cmp(&a.pass_rate)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "index": rows,
            "grades": all_grades
        }))?
    );
    Ok(())
}
