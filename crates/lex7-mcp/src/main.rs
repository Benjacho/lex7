use std::env;
use std::fs::OpenOptions;
use std::io::{self, BufRead, Read, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Result, bail};
use lex7_core::{LexStore, mcp};
use serde_json::{Value, json};

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        print_usage();
        return Ok(());
    };

    match cmd {
        "ingest" => cmd_ingest(&args[1..]),
        "serve" => cmd_serve(&args[1..]),
        "ref" => cmd_ref(&args[1..]),
        "verify" => cmd_verify(&args[1..]),
        "congreso" => cmd_congreso(&args[1..]),
        "coverage" => cmd_coverage(&args[1..]),
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => bail!("unknown subcommand '{other}'. Run `lex7-mcp --help`."),
    }
}

fn print_usage() {
    eprintln!(
        "lex7-mcp {} — Context7 for Peruvian Law (powered by leyes-pe)\n\n\
         USAGE:\n\
           lex7-mcp ingest   --snapshot <DIR> --out <DB> [--articles <JSONL>] [--catalog <DIR>] [--texts <DIR>]\n\
           lex7-mcp serve    --db <DB>\n\
           lex7-mcp ref      --db <DB> <LAW> <ARTICLE>\n\
           lex7-mcp verify   --db <DB> [--citations <JSON>] <FILE|->\n\
           lex7-mcp congreso --db <DB> [--pl <ID>] [--law <LAW>] [--query <Q>]\n\
           lex7-mcp coverage --db <DB> [--check]",
        env!("CARGO_PKG_VERSION")
    );
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].clone())
}

fn positional_args(args: &[String], flags_with_val: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if flags_with_val.contains(&args[i].as_str()) {
            i += 2;
        } else if args[i].starts_with("--") {
            i += 1;
        } else {
            out.push(args[i].clone());
            i += 1;
        }
    }
    out
}

fn cmd_ingest(args: &[String]) -> Result<()> {
    let snapshot = flag_value(args, "--snapshot")
        .unwrap_or_else(|| "data/snapshots/leyes-pe-v0.3.0".to_string());
    let out = flag_value(args, "--out").unwrap_or_else(|| "data/lex7.sqlite".to_string());
    let articles = flag_value(args, "--articles").map(PathBuf::from);
    let catalog = flag_value(args, "--catalog").map(PathBuf::from);

    let texts = flag_value(args, "--texts").map(PathBuf::from);

    let meta = LexStore::ingest_with_texts(
        &snapshot,
        articles.as_deref(),
        catalog.as_deref(),
        texts.as_deref(),
        &out,
    )?;
    println!("{}", serde_json::to_string_pretty(&meta)?);
    Ok(())
}

fn cmd_serve(args: &[String]) -> Result<()> {
    let db = flag_value(args, "--db").unwrap_or_else(|| "data/lex7.sqlite".to_string());
    let log_file = flag_value(args, "--log-file");
    let store = LexStore::open(&db)?;

    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(err) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {err}") }
                });
                writeln!(stdout, "{err_resp}")?;
                stdout.flush()?;
                continue;
            }
        };
        let (resp_opt, trace) = mcp::handle_request_with_trace(&store, &req);
        if let Some(resp) = resp_opt {
            writeln!(stdout, "{resp}")?;
            stdout.flush()?;
        }

        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let req_args = req.pointer("/params/arguments").cloned();
        let entry = json!({
            "ts_ms": ts_ms,
            "method": trace.method,
            "tool": trace.tool,
            "args": req_args,
            "latency_ms": trace.latency_ms,
            "ok": trace.ok,
            "response_bytes": trace.response_bytes,
        });
        eprintln!(
            "[lex7-mcp] method={} tool={} latency_ms={:.2} ok={} bytes={}",
            trace.method,
            trace.tool.as_deref().unwrap_or("-"),
            trace.latency_ms,
            trace.ok,
            trace.response_bytes
        );
        if let Some(ref path) = log_file {
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{entry}");
            }
        }
    }
    Ok(())
}

fn cmd_ref(args: &[String]) -> Result<()> {
    let db = flag_value(args, "--db").unwrap_or_else(|| "data/lex7.sqlite".to_string());
    let pos = positional_args(args, &["--db"]);
    if pos.len() < 2 {
        bail!("usage: lex7-mcp ref --db <DB> <LAW> <ARTICLE>");
    }
    let store = LexStore::open(&db)?;
    let res = store.get_article(&pos[0], &pos[1])?;
    println!("{}", serde_json::to_string_pretty(&res)?);
    Ok(())
}

fn cmd_verify(args: &[String]) -> Result<()> {
    let db = flag_value(args, "--db").unwrap_or_else(|| "data/lex7.sqlite".to_string());
    let citations = flag_value(args, "--citations");
    let pos = positional_args(args, &["--db", "--citations"]);
    let target = pos
        .first()
        .map(|s| s.as_str())
        .unwrap_or("-");

    let text = if target == "-" {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf)?;
        buf
    } else {
        std::fs::read_to_string(target)?
    };

    let store = LexStore::open(&db)?;
    let report = match citations {
        Some(path) => {
            let list: Vec<lex7_core::CitedArticle> = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
            store.verify_citation_list(&list, Some(&text))?
        }
        None => store.verify_citations(&text)?,
    };
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn cmd_congreso(args: &[String]) -> Result<()> {
    let db = flag_value(args, "--db").unwrap_or_else(|| "data/lex7.sqlite".to_string());
    let pl = flag_value(args, "--pl");
    let law = flag_value(args, "--law");
    let query = flag_value(args, "--query");
    let store = LexStore::open(&db)?;
    let res = store.query_congreso(query.as_deref(), pl.as_deref(), law.as_deref(), 20)?;
    println!("{}", serde_json::to_string_pretty(&res)?);
    Ok(())
}

fn cmd_coverage(args: &[String]) -> Result<()> {
    let db = flag_value(args, "--db").unwrap_or_else(|| "data/lex7.sqlite".to_string());
    let store = LexStore::open(&db)?;
    let report = store.coverage()?;
    println!("{}", serde_json::to_string_pretty(&report)?);

    // --check: the catalog must hold what SPIJ declared, and count every norm of the index.
    if args.iter().any(|a| a == "--check") {
        let mut problems: Vec<String> = report
            .kinds
            .iter()
            .filter(|k| k.cataloged < k.declared_by_spij)
            .map(|k| format!("{} ({}): SPIJ declares {}, the catalog holds {}", k.kind, k.fund, k.declared_by_spij, k.cataloged))
            .collect();
        let laws = store.meta()?.laws_count;
        if report.with_text != laws {
            problems.push(format!("{laws} norms have text, the catalog counts {}", report.with_text));
        }
        if let Some(texts) = &report.texts {
            let declared: usize = store.meta_value("texts_articles").and_then(|n| n.parse().ok()).unwrap_or(0);
            if texts.articles != declared {
                problems.push(format!("the texts declare {declared} articles, the index holds {}", texts.articles));
            }
        }
        if !problems.is_empty() {
            bail!("norm catalog is incomplete: {}", problems.join("; "));
        }
    }
    Ok(())
}
