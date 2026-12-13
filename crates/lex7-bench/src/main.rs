use std::collections::HashMap;
use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader};

use anyhow::{Result, bail};
use lex7_core::LexStore;
use lex7_core::bench::{BenchCase, ModelRunRecord, grade_record, load_cases, summarize};

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        print_usage();
        return Ok(());
    };

    match cmd {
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
        "lex7-bench {} — Deterministic Peruvian Legal AI Benchmark Grader\n\n\
         USAGE:\n\
           lex7-bench list  --bench <BENCH.jsonl>\n\
           lex7-bench grade --db <DB> --bench <BENCH.jsonl> --runs <RUNS.jsonl>",
        env!("CARGO_PKG_VERSION")
    );
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].clone())
}

fn cmd_list(args: &[String]) -> Result<()> {
    let bench_path = flag_value(args, "--bench")
        .unwrap_or_else(|| "data/bench/pilot-v0.1.jsonl".to_string());
    let cases = load_cases(&bench_path)?;
    println!("Loaded {} benchmark cases from {}:", cases.len(), bench_path);
    for c in cases {
        println!("  [{}] ({}) {}", c.id, c.category, c.prompt);
    }
    Ok(())
}

fn cmd_grade(args: &[String]) -> Result<()> {
    let db_path = flag_value(args, "--db").unwrap_or_else(|| "data/lex7.sqlite".to_string());
    let bench_path = flag_value(args, "--bench")
        .unwrap_or_else(|| "data/bench/pilot-v0.1.jsonl".to_string());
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
