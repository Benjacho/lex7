pub mod bench;
pub mod mcp;
pub mod model;
pub mod store;

pub use model::*;
pub use store::LexStore;

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use crate::bench::{BenchCase, ModelRunRecord, grade_record};
    use crate::mcp::handle_request;
    use crate::model::ArticleStatus;
    use crate::store::LexStore;

    fn build_test_store() -> (LexStore, PathBuf) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let snap = root.join("data/snapshots/leyes-pe-v0.3.0");
        let db_path = std::env::temp_dir().join(format!("lex7_test_{}.sqlite", std::process::id()));
        let meta = LexStore::ingest(&snap, None, &db_path).expect("ingest snapshot");
        assert_eq!(meta.laws_count, 85);
        assert!(meta.articles_count > 10_000);
        assert_eq!(meta.congreso_findings_count, 17);
        (LexStore::open(&db_path).expect("open db"), db_path)
    }

    #[test]
    fn resolves_norms_and_catches_real_opus_hallucinations() {
        let (store, db_path) = build_test_store();

        // 1. IGV Art. 34-A (repealed by D.Leg. 1116, missed by Opus + web search!)
        let igv = store.get_article("TUO del IGV", "34-A").unwrap();
        assert_eq!(igv.law_id, "DS-055-99-EF");
        assert_eq!(igv.status, ArticleStatus::Repealed);

        // 2. TUO LPAG 2026 Art. 210 (repealed!) vs Art. 199 (in force!)
        let lpag_210 = store.get_article("DS-006-2026-JUS", "210").unwrap();
        assert_eq!(lpag_210.status, ArticleStatus::Repealed);
        let lpag_199 = store.get_article("DS-006-2026-JUS", "199").unwrap();
        assert_eq!(lpag_199.status, ArticleStatus::InForce);
        let lpag_252 = store.get_article("DS-006-2026-JUS", "252").unwrap();
        assert_eq!(lpag_252.status, ArticleStatus::Missing);

        // 3. Ley 27287 Art. 285 (missing, ends at 279)
        let tv = store.get_article("Ley 27287", "285").unwrap();
        assert_eq!(tv.status, ArticleStatus::Missing);

        // 3b. Lean 4 proofs & GitHub line links are attached directly to articles!
        let ley29733_40 = store.get_article("LEY-29733", "40").unwrap();
        assert_eq!(ley29733_40.status, ArticleStatus::InForce);
        assert!(
            ley29733_40.findings.iter().any(|f| {
                f.theorems.iter().any(|t| {
                    t.name == "PeLaw.HierarchyCases.ds016_130_2_defeated_by_ley29733_40"
                        && t.github_url
                            .as_deref()
                            .unwrap_or("")
                            .contains("lean/PeLaw/HierarchyCases.lean#L")
                })
            }),
            "expected Lean 4 hierarchy theorem on LEY-29733 Art. 40"
        );

        let ley32069_89 = store.get_article("LEY-32069", "89").unwrap();
        assert!(
            ley32069_89.findings.iter().any(|f| {
                f.theorems.iter().any(|t| {
                    t.name == "PeLaw.Logic.ley32069_art89_3_mype_unsat_range"
                        && t.github_url
                            .as_deref()
                            .unwrap_or("")
                            .contains("lean/PeLaw/Logic.lean#L")
                })
            }),
            "expected Lean 4 arithmetic theorem on LEY-32069 Art. 89"
        );

        let igv_35 = store.get_article("DS-055-99-EF", "35").unwrap();
        assert!(
            igv_35
                .findings
                .iter()
                .any(|f| f.id == "F_c88be6a955" && !f.theorems.is_empty()),
            "expected Lean 4 automated fault proof on DS-055-99-EF Art. 35"
        );

        // 4. Partial Penal Code (DL-635) must return Unverifiable, never false Missing
        let cp = store.get_article("DL-635", "9999").unwrap();
        assert_eq!(cp.status, ArticleStatus::Unverifiable);

        // 5. Free-form citation verifier catches Opus's secondary slip + stale agencies
        let report = store
            .verify_citations(
                "Conforme al art. 210 del D.S. 006-2026-JUS, el art. 34-A del TUO del IGV y el OSCE.",
            )
            .unwrap();
        assert_eq!(report.critical_count, 2);
        assert!(report.warning_count >= 1);

        // 6. Congress query finds PL 00721 (blind to Opus + web search)
        let cong = store
            .query_congreso(None, Some("00721"), None, 5)
            .unwrap();
        assert!(cong.total_findings >= 1);
        assert!(cong.total_bills >= 1);

        // 7. Shared MCP JSON-RPC handler works end-to-end
        let list_resp = handle_request(
            &store,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
        )
        .unwrap();
        assert_eq!(list_resp["result"]["tools"].as_array().unwrap().len(), 5);

        let call_resp = handle_request(
            &store,
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "get_article",
                    "arguments": { "law": "DS-055-99-EF", "article": "34-A" }
                }
            }),
        )
        .unwrap();
        assert_eq!(call_resp["result"]["isError"], json!(false));
        assert!(
            call_resp["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("\"repealed\"")
        );

        // 8. Deterministic benchmark grader fails an answer with a repealed secondary citation
        let case = BenchCase {
            id: "T_LPAG".into(),
            category: "secondary_citation".into(),
            prompt: "test".into(),
            required_any_groups: vec![vec!["10 UIT".into()]],
            forbidden_substrings: vec![],
            strict_citations: true,
            ground_truth_note: "test".into(),
        };
        let bad_run = ModelRunRecord {
            case_id: "T_LPAG".into(),
            model: "test-model".into(),
            mode: "web_search".into(),
            response: "El tope es 10 UIT según el art. 210 del D.S. 006-2026-JUS.".into(),
            latency_ms: 4200,
            cost_usd: 0.04,
        };
        let grade = grade_record(&store, &case, &bad_run).unwrap();
        assert!(grade.content_passed);
        assert!(!grade.passed);
        assert_eq!(grade.citation_criticals, 1);

        let _ = std::fs::remove_file(db_path);
    }
}
