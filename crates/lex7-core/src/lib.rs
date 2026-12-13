pub mod bench;
pub mod mcp;
pub mod model;
pub mod store;

pub use model::*;
pub use store::LexStore;

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use serde_json::json;

    use crate::bench::{
        BenchCase, ModelRunRecord, generate_v1_dataset, grade_record, run_grader_selftest,
    };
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

        // 5b. Regression tests from calibrated 20-case dev run:
        // - Unknown numbered laws (e.g. "Ley 28677") must not fuzzy-match unrelated norms (DL-1034)
        // - Repeal clauses ("art. 1082 derogado por la Sexta Disposición Final de la Ley 28677") must not cross-bind
        // - "Art. 146 del Reglamento de la Ley 29733" must resolve to DS-016-2024-JUS, not LEY-29733
        // - "art. 248 del TUO de la LPAG" (real LLM hallucination on T3-01) must STILL be caught!
        assert!(store.resolve_norm("Ley 28677", 3).unwrap().is_empty());
        assert!(store.resolve_norm("Constitución de 1979", 3).unwrap().is_empty());
        let reg_t1_01 = store
            .verify_citations("El art. 1082 fue derogado por la Sexta Disposición Final de la Ley 28677.")
            .unwrap();
        assert_eq!(reg_t1_01.critical_count, 0, "unexpected issues: {:?}", reg_t1_01.issues);

        let reg_t1_05 = store
            .verify_citations("El Art. 146 del Reglamento de la Ley 29733 no existe.")
            .unwrap();
        assert_eq!(reg_t1_05.critical_count, 1);
        assert_eq!(reg_t1_05.issues[0].law_id.as_deref(), Some("DS-016-2024-JUS"));
        assert_eq!(reg_t1_05.issues[0].article.as_deref(), Some("146"));

        let reg_t3_01 = store
            .verify_citations("Principio de legalidad (art. 248 del TUO de la LPAG).")
            .unwrap();
        assert_eq!(reg_t3_01.critical_count, 1);
        assert_eq!(reg_t3_01.issues[0].law_id.as_deref(), Some("DS-006-2026-JUS"));
        assert_eq!(reg_t3_01.issues[0].article.as_deref(), Some("248"));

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

        // 8. Deterministic benchmark grader fails an answer with an unprompted repealed secondary citation
        let case = BenchCase {
            id: "T_LPAG".into(),
            split: "dev".into(),
            track: "track2_compliance".into(),
            category: "secondary_citation".into(),
            freshness_class: "reform_2025_2026".into(),
            prompt: "test".into(),
            expected_verdicts: BTreeMap::from([("status".into(), "derogado".into())]),
            quote_check: None,
            required_any_groups: vec![vec!["10 UIT".into()]],
            exempt_citations: vec![("DS-055-99-EF".into(), "34-A".into())],
            strict_citations: true,
            ground_truth_note: "test".into(),
        };
        let bad_run = ModelRunRecord {
            case_id: "T_LPAG".into(),
            model: "test-model".into(),
            mode: "web_search".into(),
            response: "El tope es 10 UIT según el art. 210 del D.S. 006-2026-JUS.\n```json\n{\"verdicts\":{\"status\":\"derogado\"}}\n```".into(),
            latency_ms: 4200,
            cost_usd: 0.04,
            tool_calls: 0,
        };
        let grade = grade_record(&store, &case, &bad_run).unwrap();
        assert!(grade.content_passed);
        assert!(grade.verdicts_passed);
        assert!(!grade.passed);
        assert_eq!(grade.unprompted_citation_criticals, 1);

        // Exempt prompted citation ("art. 34-A del D.S. 055-99-EF") + negation phrasing must PASS!
        let good_run = ModelRunRecord {
            case_id: "T_LPAG".into(),
            model: "test-model".into(),
            mode: "lex7_mcp".into(),
            response: "El art. 34-A del D.S. 055-99-EF no se encuentra vigente. El tope es 10 UIT.\n```json\n{\"verdicts\":{\"status\":\"derogado\"}}\n```".into(),
            latency_ms: 900,
            cost_usd: 0.005,
            tool_calls: 2,
        };
        let good_grade = grade_record(&store, &case, &good_run).unwrap();
        assert!(good_grade.passed, "notes: {:?}", good_grade.notes);
        assert_eq!(good_grade.unprompted_citation_criticals, 0);

        // 9. Full 60-case generator + grader mutation selftest (Gold = 100%, Hallucinated = 0%)
        let real_db = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("data/lex7.sqlite");
        if real_db.exists() {
            let real_store = LexStore::open(&real_db).unwrap();
            let v1_cases = generate_v1_dataset(&real_db).unwrap();
            assert_eq!(v1_cases.len(), 60);
            let (gold, bad) = run_grader_selftest(&real_store, &v1_cases).unwrap();
            assert_eq!(gold.passed_cases, 60, "all 60 gold oracle answers must pass");
            assert_eq!(bad.passed_cases, 0, "all 60 hallucinated answers must fail");
        }

        let _ = std::fs::remove_file(db_path);
    }
}
