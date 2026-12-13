use std::collections::HashMap;
use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;

use anyhow::{Result, bail};
use lex7_core::LexStore;
use lex7_core::bench::{
    BenchCase, ModelRunRecord, generate_v1_dataset, grade_record, load_cases, run_grader_selftest,
    summarize, write_cases,
};

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        print_usage();
        return Ok(());
    };

    match cmd {
        "generate" => cmd_generate(&args[1..]),
        "selftest" => cmd_selftest(&args[1..]),
        "list" => cmd_list(&args[1..]),
        "grade" => cmd_grade(&args[1..]),
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => bail!("unknown subcommand '{other}'. Run `lex7-bench --help`."),
    }
}

fn print_usage() {
    eprintln!(
        "lex7-bench {} — Deterministic Peruvian Legal AI Benchmark Suite\n\n\
         USAGE:\n\
           lex7-bench generate --db <DB> --out-dir <DIR>\n\
           lex7-bench selftest --db <DB> --bench <BENCH.jsonl>\n\
           lex7-bench list     --bench <BENCH.jsonl>\n\
           lex7-bench grade    --db <DB> --bench <BENCH.jsonl> --runs <RUNS.jsonl>",
        env!("CARGO_PKG_VERSION")
    );
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].clone())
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
