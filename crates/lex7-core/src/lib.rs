pub mod bench;
pub mod catalog;
pub mod mcp;
pub mod model;
pub mod store;
pub mod texts;

pub use model::*;
pub use catalog::CatalogLookup;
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

    fn build_test_store(tag: &str) -> (LexStore, PathBuf) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let snap = root.join("data/snapshots/leyes-pe-v0.3.0");
        let db_path = std::env::temp_dir().join(format!("lex7_test_{tag}_{}.sqlite", std::process::id()));
        let meta = LexStore::ingest(&snap, None, &db_path).expect("ingest snapshot");
        assert_eq!(meta.laws_count, 85);
        assert!(meta.articles_count > 10_000);
        assert_eq!(meta.congreso_findings_count, 17);
        (LexStore::open(&db_path).expect("open db"), db_path)
    }

    #[test]
    fn resolves_norms_and_catches_real_opus_hallucinations() {
        let (store, db_path) = build_test_store("core");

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

        // 9. Full 70-case generator + grader mutation selftest (Gold = 100%, Hallucinated = 0%)
        let real_db = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("data/lex7.sqlite");
        if real_db.exists() {
            let real_store = LexStore::open(&real_db).unwrap();
            let v1_cases = generate_v1_dataset(&real_db).unwrap();
            assert_eq!(v1_cases.len(), 70);
            let (gold, bad) = run_grader_selftest(&real_store, &v1_cases).unwrap();
            assert_eq!(gold.passed_cases, 70, "all 70 gold oracle answers must pass");
            assert_eq!(bad.passed_cases, 0, "all 70 hallucinated answers must fail");
        }

        let _ = std::fs::remove_file(db_path);
    }

    fn cited(report: &crate::VerifyReport) -> Vec<(&str, &str)> {
        let mut found: Vec<(&str, &str)> = report
            .verified_citations
            .iter()
            .map(|c| (c.law_id.as_str(), c.article.as_str()))
            .collect();
        found.sort();
        found
    }

    #[test]
    fn reads_citations_the_way_rulings_write_them() {
        let (store, db_path) = build_test_store("rulings");

        // Numerals, court abbreviations, a missing "del", lists and chains that share one norm.
        let report = store
            .verify_citations(
                "Conforme al art. 431.1 del CPP y al art. 429.2 CPP, la variación se rige por el artículo \
                 255.2 concordante con el artículo 283 del Código Procesal Penal. Los artículos 268, 269 \
                 y 270 del NCPP regulan la prisión preventiva. Véase el art. 2, inc. 24, lit. f, de la \
                 Constitución, el art. 1969 CC y el art. 45-A del CP.",
            )
            .unwrap();
        assert_eq!(
            cited(&report),
            vec![
                ("CON-1993", "2"),
                ("DL-295", "1969"),
                ("DL-635", "45-A"),
                ("DL-957", "255"),
                ("DL-957", "268"),
                ("DL-957", "269"),
                ("DL-957", "270"),
                ("DL-957", "283"),
                ("DL-957", "429"),
                ("DL-957", "431"),
            ]
        );
        assert_eq!(report.critical_count, 0, "unexpected issues: {:?}", report.issues);
        assert_eq!(report.unchecked_count, 0, "unchecked: {:?}", report.unchecked);
        assert_eq!(report.notice, None);

        // An article that does not exist is still caught when the code is abbreviated.
        let report = store.verify_citations("Según el art. 9999 del CPP.").unwrap();
        assert_eq!(report.critical_count, 1);
        assert_eq!(report.issues[0].kind, "missing_article");
        assert_eq!(report.issues[0].law_id.as_deref(), Some("DL-957"));

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn reports_what_it_could_not_check_instead_of_looking_clean() {
        let (store, db_path) = build_test_store("unchecked");

        // An article with no norm in sight is listed, not dropped.
        let report = store
            .verify_citations("El artículo 283 es claro, y el citado artículo se aplica al caso.")
            .unwrap();
        assert!(report.verified_citations.is_empty());
        assert_eq!(report.mentions_count, 1);
        assert_eq!(report.unchecked_count, 1);
        assert_eq!(report.unchecked[0].reason, "norm_not_identified");
        assert!(report.notice.is_some());

        // So is an article of a norm the index does not hold.
        let report = store.verify_citations("Según el art. 5 de la Ley 28677.").unwrap();
        assert_eq!(report.critical_count, 0);
        assert_eq!(report.unchecked[0].reason, "norm_not_in_index");
        assert_eq!(report.unchecked[0].quote, "art. 5 de la Ley 28677");

        // A text with no citations says so: all zeros must not read as "clean".
        let report = store.verify_citations("Texto sin ninguna cita.").unwrap();
        assert_eq!(report.mentions_count, 0);
        assert!(report.notice.is_some());

        // A Roman numeral is counted even without "del Título Preliminar" after it...
        let report = store
            .verify_citations(
                "Conforme al art. VI del Código Procesal Constitucional y al Título Preliminar, \
                 artículo VII, del Código Procesal Penal. El artículo IX es claro.",
            )
            .unwrap();
        assert_eq!(cited(&report), vec![("DL-957", "TP-VII"), ("LEY-31307", "TP-VI")]);
        assert_eq!(report.mentions_count, 3);
        assert_eq!(report.unchecked[0].reason, "norm_not_identified");

        // ...and a numeral the preliminary title does not reach is listed, not accused.
        let report = store.verify_citations("Según el art. XL del Código Civil.").unwrap();
        assert_eq!(report.critical_count, 0, "unexpected issues: {:?}", report.issues);
        assert_eq!(report.unchecked[0].reason, "article_ambiguous");

        // A norm borrowed from the next citation may confirm an article, never accuse it.
        let report = store
            .verify_citations("El artículo 283 y el artículo 2 de la Constitución son aplicables.")
            .unwrap();
        assert_eq!(cited(&report), vec![("CON-1993", "2")]);
        assert_eq!(report.critical_count, 0, "unexpected issues: {:?}", report.issues);
        assert_eq!(report.unchecked[0].reason, "norm_ambiguous");

        let _ = std::fs::remove_file(db_path);
    }

    fn listed(law: &str, article: &str, quote: &str) -> crate::CitedArticle {
        crate::CitedArticle {
            law: law.to_string(),
            article: article.to_string(),
            quote: quote.to_string(),
        }
    }

    #[test]
    fn verifies_the_citations_a_reader_lists() {
        let (store, db_path) = build_test_store("listed");
        let text = "La variación se rige por el artículo 255.2 concordante con el artículo 283 del Código \
                    Procesal Penal. Según el numeral VI del Título Preliminar del Código adjetivo \
                    constitucional, la sentencia no es vinculante. Véase el art. 5 de la Ley 28677 y el \
                    artículo 12 de la ley de la materia. Además, el art. 9999 del CPP.";
        let report = store
            .verify_citation_list(
                &[
                    listed("Código Procesal Penal", "283", "artículo 283 del Código Procesal Penal"),
                    // A form no pattern reads: the reader names the norm.
                    listed(
                        "Nuevo Código Procesal Constitucional",
                        "VI del Título Preliminar",
                        "numeral VI del Título Preliminar del Código adjetivo constitucional",
                    ),
                    listed("Ley 28677", "5", "art. 5 de la Ley 28677"),
                    // Not in the document.
                    listed("Código Civil", "1969", "artículo 1969 del Código Civil"),
                    listed("CPP", "9999", "art. 9999 del CPP"),
                ],
                Some(text),
            )
            .unwrap();

        let by_source = |source: &str| -> Vec<(&str, &str)> {
            let mut found: Vec<(&str, &str)> = report
                .verified_citations
                .iter()
                .filter(|c| c.source.as_deref() == Some(source))
                .map(|c| (c.law_id.as_str(), c.article.as_str()))
                .collect();
            found.sort();
            found
        };
        assert_eq!(
            by_source("list"),
            vec![("DL-957", "283"), ("DL-957", "9999"), ("LEY-31307", "TP-VI")]
        );
        // The list left article 255 out: lex7 read it from the text and says so.
        assert_eq!(by_source("text"), vec![("DL-957", "255")]);
        assert!(report.notice.as_deref().unwrap_or("").contains("1 cita(s)"));

        // The article's own title comes back, to tell a right number in the wrong norm.
        let tp = report.verified_citations.iter().find(|c| c.article == "TP-VI").unwrap();
        assert_eq!(tp.heading.as_deref(), Some("Artículo TP-VI"));

        assert_eq!(report.critical_count, 1);
        assert_eq!(report.issues[0].article.as_deref(), Some("9999"));

        let mut reasons: Vec<(&str, &str)> = report
            .unchecked
            .iter()
            .map(|u| (u.reason.as_str(), u.quote.as_str()))
            .collect();
        reasons.sort();
        assert_eq!(reasons.len(), 3, "unchecked: {:?}", report.unchecked);
        assert_eq!(reasons[0], ("norm_not_identified", "artículo 12 de la ley de la materia. Además, el"));
        assert_eq!(reasons[1], ("norm_not_in_index", "art. 5 de la Ley 28677"));
        assert_eq!(reasons[2], ("quote_not_in_text", "artículo 1969 del Código Civil"));

        // A norm the index does not hold is never taken for one with a similar name, and where
        // the reader and lex7 read the same passage differently, the reader's norm stands.
        let text = "Según el artículo 155-E de la Ley Orgánica del Poder Judicial y el artículo 5 del \
                    Código Procesal Constitucional, vigente al interponerse la demanda, hoy regulado en \
                    el artículo 7 del Nuevo Código Procesal Constitucional.";
        let report = store
            .verify_citation_list(
                &[
                    listed(
                        "Ley Orgánica del Poder Judicial",
                        "155-E",
                        "artículo 155-E de la Ley Orgánica del Poder Judicial",
                    ),
                    listed(
                        "Código Procesal Constitucional de 2004, Ley 28237",
                        "5",
                        "artículo 5 del Código Procesal Constitucional",
                    ),
                    listed(
                        "Nuevo Código Procesal Constitucional",
                        "7",
                        "artículo 7 del Nuevo Código Procesal Constitucional",
                    ),
                ],
                Some(text),
            )
            .unwrap();
        assert_eq!(cited(&report), vec![("LEY-31307", "7")]);
        assert_eq!(report.critical_count, 0, "unexpected issues: {:?}", report.issues);
        let mut reasons: Vec<&str> = report.unchecked.iter().map(|u| u.reason.as_str()).collect();
        reasons.sort();
        assert_eq!(reasons, vec!["norm_not_in_index", "norm_repealed"]);
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.kind == "repealed_law_mention" && i.law_id.as_deref() == Some("LEY-28237"))
        );
        // Read without a list, the same passage is taken for today's code.
        let alone = store.verify_citations(text).unwrap();
        assert_eq!(cited(&alone), vec![("LEY-31307", "5"), ("LEY-31307", "7")]);

        // Without the text nothing can be cross-checked, and the report says so.
        let report = store
            .verify_citation_list(&[listed("CPP", "283", "")], None)
            .unwrap();
        assert_eq!(cited(&report), vec![("DL-957", "283")]);
        assert!(report.notice.as_deref().unwrap_or("").contains("No se envió `text`"));

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn the_benchmark_grader_keeps_its_preregistered_reading() {
        let (store, db_path) = build_test_store("prereg");

        // Explicit citations are graded as before...
        let report = store
            .verify_citations_prereg("Principio de legalidad (art. 248 del TUO de la LPAG).")
            .unwrap();
        assert_eq!(report.critical_count, 1);

        // ...and the forms the product now reads stay invisible to the grader.
        let report = store.verify_citations_prereg("Según el art. 9999 del CPP.").unwrap();
        assert_eq!(report.critical_count, 0);
        assert!(report.verified_citations.is_empty());
        assert!(report.unchecked.is_empty());
        assert_eq!(report.notice, None);

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn verifies_preliminary_title_citations_as_lawyers_write_them() {
        let (store, db_path) = build_test_store("tp");

        // Every spelling of the same designation resolves to the index key `TP-VI`.
        for spelling in [
            "TP-VI",
            "VI",
            "vi del título preliminar",
            "Artículo VI del Título Preliminar",
            "Título Preliminar, artículo VI",
            "T.P. VI",
        ] {
            let res = store.get_article("Código Civil", spelling).unwrap();
            assert_eq!(res.article, "TP-VI", "spelling: {spelling}");
            assert_eq!(res.status, ArticleStatus::InForce, "spelling: {spelling}");
        }
        // Arabic, lettered and single-article designations keep their keys.
        assert_eq!(crate::store::normalize_art_key("Art. 34-A"), "34-A");
        assert_eq!(crate::store::normalize_art_key("210"), "210");
        assert_eq!(crate::store::normalize_art_key("único"), "UNICO");
        assert_eq!(crate::store::normalize_art_key("XL"), "XL");

        // Free text: the natural forms are detected instead of silently skipped.
        let report = store
            .verify_citations(
                "Según el artículo II del Título Preliminar del Código Civil, el art. VII del T.P. del \
                 Código Civil, el artículo IX del Título Preliminar del Código Procesal Penal y la \
                 Norma IV del Título Preliminar del Código Tributario.",
            )
            .unwrap();
        let found: Vec<(&str, &str)> = report
            .verified_citations
            .iter()
            .map(|c| (c.law_id.as_str(), c.article.as_str()))
            .collect();
        assert_eq!(
            found,
            vec![
                ("DL-295", "TP-II"),
                ("DL-295", "TP-VII"),
                ("DL-957", "TP-IX"),
                ("DS-133-2013-EF", "TP-IV"),
            ]
        );
        assert!(report.verified_citations.iter().all(|c| c.status == ArticleStatus::InForce));
        assert_eq!(report.critical_count, 0);

        // A numeral past the end of the Título Preliminar is a provable hallucination.
        let beyond = store.get_article("Código Civil", "TP-XV").unwrap();
        assert_eq!(beyond.status, ArticleStatus::Missing);
        assert_eq!(beyond.reason, "beyond_preliminary_title");
        let report = store
            .verify_citations("Conforme al artículo XV del Título Preliminar del Código Civil.")
            .unwrap();
        assert_eq!(report.critical_count, 1);
        assert_eq!(report.issues[0].kind, "missing_article");

        // "norma" followed by an arabic number is not a citation and must not hide the real one.
        let report = store
            .verify_citations("La norma 2 del artículo 1969 del Código Civil es clara.")
            .unwrap();
        assert_eq!(report.verified_citations.len(), 1);
        assert_eq!(report.verified_citations[0].article, "1969");

        let _ = std::fs::remove_file(db_path);
    }

    /// A store whose catalog walked `kinds` in full, fetched on 2026-12-14. It lists three norms
    /// without text, the Ley 29733 the index holds, and enough of each numbering for the catalog
    /// to know where it ends: leyes up to 33500, decretos legislativos up to 1700 (1300 is
    /// missing), and the decretos supremos 1 to 20 of MIDIS in 2019 and in 2026. Of IN it lists
    /// 20 for 2019 that stop in May, and of MC only 3.
    /// Texts as `scripts/spij-texts.py` writes them: a norm leyes-pe lacks, the second document
    /// of the Código Penal, and two articles of the Código Civil read again.
    fn write_texts(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lex7_texts_{tag}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let article = |law: &str, art: &str, status: &str, spij: &str| {
            json!({"law_id": law, "art": art, "status": status, "spij_id": spij,
                   "heading": format!("Artículo {art}.- Leído"), "text": format!("Artículo {art}.- Texto leído de {spij}.")})
        };
        let mut rows = vec![article("LEY-30933", "TP-I", "in_force", "H1233998")];
        rows.extend((1..=5).map(|n| article("LEY-30933", &n.to_string(), if n == 3 { "repealed" } else { "in_force" }, "H1233998")));
        rows.extend(["201", "202", "317", "401-A"].map(|art| article("DL-635", art, "in_force", "H1373649")));
        rows.push(article("DL-635", "262", "repealed", "H1373649"));
        rows.extend(["659", "659-F"].map(|art| article("DL-295", art, "in_force", "H682684")));
        let body: String = rows.iter().map(|row| format!("{row}\n")).collect();
        std::fs::write(dir.join("spij-texts.jsonl"), body).unwrap();
        let manifest = json!({
            "fetched_at": "2026-12-14",
            "articles_sha256": "fixture",
            "articles": rows.len(),
            "norms": [
                {"id": "LEY-30933", "spij_id": "H1233998", "kind": "LEY", "number": "30933", "extends": false, "last": 5,
                 "title": "Ley de desalojo con intervención notarial (Ley N.° 30933)", "short": "Ley de desalojo notarial",
                 "aliases": ["Ley de desalojo con intervención notarial", "Ley 30933"], "why": "",
                 "documents": [{"spij_id": "H1233998", "read": 6}]},
                {"id": "DL-635", "extends": true, "last": 452, "why": "second document",
                 "documents": [{"spij_id": "H1373649", "from": 201, "read": 5}]},
                {"id": "DL-295", "extends": true, "why": "read again",
                 "documents": [{"spij_id": "H682684", "articles": ["659", "659-F"], "read": 2}]},
            ],
        });
        std::fs::write(dir.join("spij-texts.manifest.json"), manifest.to_string()).unwrap();
        dir
    }

    fn snapshot_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/snapshots/leyes-pe-v0.3.0")
    }

    #[test]
    fn texts_add_norms_and_replace_only_what_their_documents_stand_for() {
        let (base, base_path) = build_test_store("texts_base");
        let texts = write_texts("plain");
        let db_path = std::env::temp_dir().join(format!("lex7_test_texts_{}.sqlite", std::process::id()));
        let meta = LexStore::ingest_with_texts(snapshot_dir(), None, None, Some(&texts), &db_path).expect("ingest with texts");
        let store = LexStore::open(&db_path).unwrap();
        assert_eq!(meta.laws_count, 86);

        // A norm leyes-pe lacks: its articles answer like any other, and say they were only read.
        let read = store.get_article("Ley 30933", "2").unwrap();
        assert_eq!((read.law_id.as_str(), read.status), ("LEY-30933", ArticleStatus::InForce));
        assert_eq!(read.text_level.as_deref(), Some("read"));
        assert!(read.text.as_deref().unwrap().contains("Texto leído de H1233998"));
        assert_eq!(store.get_article("Ley de desalojo con intervención notarial", "3").unwrap().status, ArticleStatus::Repealed);
        assert_eq!(store.get_article("Ley 30933", "TP-I").unwrap().status, ArticleStatus::InForce);
        // It read whole, so an article past its last one does not exist.
        assert_eq!(store.get_article("Ley 30933", "9").unwrap().status, ArticleStatus::Missing);

        // The Código Penal: what leyes-pe held above article 200 came from the wrong document.
        assert_eq!(base.get_article("Código Penal", "203").unwrap().status, ArticleStatus::InForce);
        assert_ne!(store.get_article("Código Penal", "203").unwrap().status, ArticleStatus::InForce);
        let second = store.get_article("Código Penal", "317").unwrap();
        assert_eq!((second.status, second.text_level.as_deref()), (ArticleStatus::InForce, Some("read")));
        assert_eq!(second.spij_id, "H1373649");
        assert!(second.spij_url.ends_with("H1373649"));
        assert_eq!(second.max_num, 452);
        assert_eq!(store.get_article("Código Penal", "262").unwrap().status, ArticleStatus::Repealed);
        assert_eq!(store.get_article("Código Penal", "401-A").unwrap().status, ArticleStatus::InForce);
        // Below 201 nothing changes, and the answer does not mention a level at all.
        let first = store.get_article("Código Penal", "100").unwrap();
        let before = base.get_article("Código Penal", "100").unwrap();
        assert_eq!(serde_json::to_value(&first).unwrap(), {
            let mut expected = serde_json::to_value(&before).unwrap();
            expected["max_num"] = json!(452);
            expected
        });
        assert!(serde_json::to_value(&first).unwrap().get("text_level").is_none());

        // Two articles read again: only those two change.
        assert_eq!(store.get_article("Código Civil", "659-F").unwrap().text_level.as_deref(), Some("read"));
        assert!(store.get_article("Código Civil", "659").unwrap().text.unwrap().contains("Texto leído de H682684"));
        assert_eq!(
            serde_json::to_value(store.get_article("Código Civil", "658").unwrap()).unwrap(),
            serde_json::to_value(base.get_article("Código Civil", "658").unwrap()).unwrap()
        );
        // A citation checked against read text says so.
        let report = store.verify_citations("Según el artículo 2 de la Ley 30933 y el artículo 1969 del Código Civil.").unwrap();
        let level = |law: &str| report.verified_citations.iter().find(|c| c.law_id == law).map(|c| c.text_level.clone());
        assert_eq!(level("LEY-30933"), Some(Some("read".to_string())));
        assert_eq!(level("DL-295"), Some(None));

        let _ = std::fs::remove_dir_all(texts);
        let _ = std::fs::remove_file(db_path);
        let _ = std::fs::remove_file(base_path);
    }

    #[test]
    fn texts_that_do_not_fit_the_snapshot_are_refused() {
        let out = std::env::temp_dir().join(format!("lex7_test_texts_bad_{}.sqlite", std::process::id()));
        let rewrite = |tag: &str, edit: &dyn Fn(&mut serde_json::Value)| {
            let dir = write_texts(tag);
            let path = dir.join("spij-texts.manifest.json");
            let mut manifest: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            edit(&mut manifest);
            std::fs::write(&path, manifest.to_string()).unwrap();
            let result = LexStore::ingest_with_texts(snapshot_dir(), None, None, Some(&dir), &out);
            let _ = std::fs::remove_dir_all(dir);
            result.err().map(|err| err.to_string()).unwrap_or_default()
        };
        // A norm leyes-pe already holds cannot be added whole, and one it lacks cannot be extended.
        assert!(rewrite("adds", &|m| m["norms"][1]["extends"] = json!(false)).contains("which the leyes-pe snapshot holds"));
        assert!(rewrite("extends", &|m| m["norms"][0]["extends"] = json!(true)).contains("which the leyes-pe snapshot lacks"));
        // The file must hold what the manifest declares.
        assert!(rewrite("count", &|m| m["articles"] = json!(99)).contains("declares 99 articles"));
        // An article outside what its document stands for would silently replace a verified one.
        assert!(rewrite("range", &|m| m["norms"][2]["documents"][0]["articles"] = json!(["659"])).contains("659-F"));
        let _ = std::fs::remove_file(out);
    }

    fn build_cataloged_store(tag: &str, kinds: &[&str]) -> (LexStore, PathBuf, usize) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let snap = root.join("data/snapshots/leyes-pe-v0.3.0");
        let dir = std::env::temp_dir().join(format!("lex7_catalog_{tag}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut rows = vec![
            json!({"spij_id": "H1233998", "kind": "LEY", "number": "30933", "fund": "vigente", "published": "2019-04-24",
                   "issuer": "CONGRESO DE LA REPUBLICA",
                   "title": "Ley que regula el procedimiento especial de desalojo con intervención notarial"}),
            // SPIJ files many norms in both of its sets: such a norm is not an archived one.
            json!({"spij_id": "H1000001", "kind": "LEY", "number": "30933", "fund": "historico", "published": "2019-04-24",
                   "issuer": "CONGRESO DE LA REPUBLICA",
                   "title": "Ley que regula el procedimiento especial de desalojo con intervención notarial"}),
            json!({"spij_id": "H911269", "kind": "LEY", "number": "28677", "fund": "historico", "published": "2006-03-01",
                   "issuer": "CONGRESO DE LA REPUBLICA", "title": "Ley de la Garantía Mobiliaria"}),
            json!({"spij_id": "H1171660", "kind": "DECRETO LEGISLATIVO", "number": "1341", "fund": "historico",
                   "published": "2017-01-07", "issuer": "PODER EJECUTIVO",
                   "title": "Decreto Legislativo que modifica la Ley Nº 30225, Ley de Contrataciones del Estado"}),
            json!({"spij_id": "H1034642", "kind": "LEY", "number": "29733", "fund": "vigente", "published": "2011-07-03",
                   "issuer": "CONGRESO DE LA REPUBLICA", "title": "Ley de protección de datos personales"}),
            json!({"spij_id": "H682706", "kind": "DECRETO SUPREMO", "number": "017-93-JUS", "fund": "vigente",
                   "published": "1993-06-02", "issuer": "JUSTICIA",
                   "title": "Texto Único Ordenado de la Ley Orgánica del Poder Judicial"}),
        ];
        let mut filler = |kind: &str, number: String, published: &str| {
            rows.push(json!({"spij_id": format!("F-{kind}-{number}"), "kind": kind, "number": number,
                             "fund": "vigente", "published": published, "issuer": "", "title": "Norma de relleno"}));
        };
        (33001..=33500).for_each(|n| filler("LEY", n.to_string(), "2026-12-01"));
        (1201..=1700)
            .filter(|n| ![1300, 1341].contains(n))
            .for_each(|n| filler("DECRETO LEGISLATIVO", n.to_string(), "2026-12-01"));
        (1..=20).for_each(|n| filler("DECRETO SUPREMO", format!("{n:03}-2019-MIDIS"), "2019-12-20"));
        (1..=20).for_each(|n| filler("DECRETO SUPREMO", format!("{n:03}-2026-MIDIS"), "2026-11-20"));
        (1..=20).for_each(|n| filler("DECRETO SUPREMO", format!("{n:03}-2019-IN"), "2019-05-10"));
        (1..=3).for_each(|n| filler("DECRETO SUPREMO", format!("{n:03}-2019-MC"), "2019-12-20"));
        let body: String = rows.iter().map(|row| format!("{row}\n")).collect();
        std::fs::write(dir.join("spij-catalog.jsonl"), body).unwrap();
        let manifest = json!({
            "fetched_at": "2026-12-14",
            "sha256": "fixture",
            "norms": rows.len(),
            "kinds": kinds
                .iter()
                .flat_map(|kind| ["vigente", "historico"].map(|fund| json!({"kind": kind, "fund": fund, "declared": 1, "fetched": 1})))
                .collect::<Vec<_>>(),
        });
        std::fs::write(dir.join("spij-catalog.manifest.json"), manifest.to_string()).unwrap();

        let db_path = std::env::temp_dir().join(format!("lex7_test_{tag}_{}.sqlite", std::process::id()));
        LexStore::ingest_with_catalog(&snap, None, Some(&dir), &db_path).expect("ingest with catalog");
        let _ = std::fs::remove_dir_all(dir);
        (LexStore::open(&db_path).expect("open db"), db_path, rows.len())
    }

    #[test]
    fn tells_a_norm_without_text_from_one_that_does_not_exist() {
        use crate::CatalogLookup;

        let (store, db_path, listed_norms) =
            build_cataloged_store("catalog", &["LEY", "DECRETO LEGISLATIVO", "DECRETO SUPREMO"]);
        let not_listed = |kind: &str, number: &str, last_number: i64| CatalogLookup::NotListed {
            kind: kind.to_string(),
            number: number.to_string(),
            last_number,
            as_of: "2026-12-14".to_string(),
        };
        let undetermined = |kind: &str, number: &str| CatalogLookup::Undetermined {
            kind: kind.to_string(),
            number: number.to_string(),
            as_of: "2026-12-14".to_string(),
        };

        // SPIJ lists the norm; the index has no articles for it.
        let CatalogLookup::Listed(found) = store.catalog_lookup("Ley N° 30933") else {
            panic!("Ley 30933 should be listed");
        };
        assert_eq!((found[0].spij_id.as_str(), found[0].fund.as_str()), ("H1233998", "vigente"));
        assert_eq!((found[0].level, found[0].law_id.as_deref()), (0, None));

        // A norm of the index is listed with its text.
        let CatalogLookup::Listed(found) = store.catalog_lookup("Ley 29733") else {
            panic!("Ley 29733 should be listed");
        };
        assert_eq!((found[0].level, found[0].law_id.as_deref()), (3, Some("LEY-29733")));

        // "No such norm" is said of a number far past the last one of its kind.
        assert_eq!(store.catalog_lookup("Decreto Legislativo 9999"), not_listed("DECRETO LEGISLATIVO", "9999", 1700));
        // Not of one a newer norm may have taken since the catalog was fetched,
        assert_eq!(store.catalog_lookup("Decreto Legislativo 1750"), undetermined("DECRETO LEGISLATIVO", "1750"));
        // nor of one missing inside the numbering, which is a norm SPIJ does not list.
        assert_eq!(store.catalog_lookup("Decreto Legislativo 1300"), undetermined("DECRETO LEGISLATIVO", "1300"));
        // And only where the catalog holds every kind the number could be filed under: a
        // "Ley N" may also be a decreto ley or a resolución legislativa.
        assert_eq!(store.catalog_lookup("Ley 99999"), undetermined("LEY", "99999"));

        // Decretos supremos are numbered again every year, in every sector.
        assert_eq!(store.catalog_lookup("Decreto Supremo 450-2019-MIDIS"), not_listed("DECRETO SUPREMO", "450-2019-MIDIS", 20));
        assert_eq!(store.catalog_lookup("Decreto Supremo 021-2019-MIDIS"), undetermined("DECRETO SUPREMO", "021-2019-MIDIS"));
        assert_eq!(store.catalog_lookup("Decreto Supremo 450-2019-XYZ"), undetermined("DECRETO SUPREMO", "450-2019-XYZ"));
        // Nor where SPIJ's listing of the year stops early, or holds too few norms to tell.
        assert_eq!(store.catalog_lookup("Decreto Supremo 450-2019-IN"), undetermined("DECRETO SUPREMO", "450-2019-IN"));
        assert_eq!(store.catalog_lookup("Decreto Supremo 450-2019-MC"), undetermined("DECRETO SUPREMO", "450-2019-MC"));
        // 2026 had not ended when the catalog was fetched.
        assert_eq!(store.catalog_lookup("Decreto Supremo 450-2026-MIDIS"), undetermined("DECRETO SUPREMO", "450-2026-MIDIS"));
        // A year is found whether it is written with two digits or four.
        let CatalogLookup::Listed(found) = store.catalog_lookup("Decreto Supremo N° 017-1993-JUS") else {
            panic!("D.S. 017-93-JUS should be listed");
        };
        assert_eq!(found[0].spij_id, "H682706");
        assert_eq!(store.catalog_lookup("Ley Orgánica del Poder Judicial"), CatalogLookup::Unknown);
        // A name that carries a law's number further on names something else.
        for name in [
            "Reglamento de la Ley 30933",
            "Reglamento de la Ley de Seguridad y Salud en el Trabajo, Ley 29783",
            "Decreto Supremo que reglamenta la Ley 29783",
            "Ley que modifica la Ley 29733",
            "T.U.O. de la Ley 27444",
        ] {
            assert_eq!(store.catalog_lookup(name), CatalogLookup::Unknown, "{name}");
        }
        // "la Ley 2015-2016" is a span of years, not the law 2015.
        assert_eq!(store.catalog_lookup("Ley 2015-2016"), CatalogLookup::Unknown);

        let text = "Según el artículo 5 de la Ley 30933, el artículo 3 de la Ley 28677, el artículo 2 del \
                    Decreto Legislativo 9999 y el artículo 184 de la Ley Orgánica del Poder Judicial.";
        let report = store
            .verify_citation_list(
                &[
                    listed("Ley 30933", "5", "artículo 5 de la Ley 30933"),
                    listed("Ley 28677", "3", "artículo 3 de la Ley 28677"),
                    listed("Decreto Legislativo 9999", "2", "artículo 2 del Decreto Legislativo 9999"),
                    listed("Ley Orgánica del Poder Judicial", "184", "artículo 184 de la Ley Orgánica del Poder Judicial"),
                    listed("Ley N° 29733", "40", "artículo 40 de la Ley N° 29733"),
                ],
                None,
            )
            .unwrap();
        let outcome: Vec<(&str, Option<&str>)> = report
            .unchecked
            .iter()
            .map(|u| (u.reason.as_str(), u.norm.as_ref().map(|n| n.fund.as_str())))
            .collect();
        assert_eq!(
            outcome,
            vec![
                ("norm_without_text", Some("vigente")),
                ("norm_without_text", Some("historico")),
                ("norm_not_listed", None),
                ("norm_not_in_index", None),
            ]
        );
        // "Not listed" comes with its evidence: where the numbering ended, and on what day.
        let not_listed = &report.unchecked[2];
        assert_eq!((not_listed.last_number, not_listed.as_of.as_deref()), (Some(1700), Some("2026-12-14")));
        // The number alone finds a norm of the index.
        assert_eq!(cited(&report), vec![("LEY-29733", "40")]);

        // Reading the text on its own places the same norms.
        let report = store.verify_citations(text).unwrap();
        let mut reasons: Vec<&str> = report.unchecked.iter().map(|u| u.reason.as_str()).collect();
        reasons.sort();
        // A norm named without a number is not one the text reader can place.
        assert_eq!(reasons, vec!["norm_not_identified", "norm_not_listed", "norm_without_text", "norm_without_text"]);
        let read = report.unchecked.iter().find(|u| u.reason == "norm_not_listed").unwrap();
        assert_eq!((read.last_number, read.as_of.as_deref()), (Some(1700), Some("2026-12-14")));

        // A regulation is never checked against the law it regulates.
        let report = store
            .verify_citation_list(
                &[listed(
                    "Reglamento de la Ley de Seguridad y Salud en el Trabajo, Ley 29783",
                    "120",
                    "artículo 120 del Reglamento de la Ley de Seguridad y Salud en el Trabajo, Ley 29783",
                )],
                None,
            )
            .unwrap();
        assert!(cited(&report).is_empty() && report.issues.is_empty());
        assert_eq!(report.unchecked[0].reason, "norm_not_in_index");

        // A name that gives the number is that norm, even when its words resemble another one:
        // the regulation of this law repeats its title.
        let report = store
            .verify_citation_list(
                &[listed(
                    "Ley 29733, Ley de Protección de Datos Personales",
                    "40",
                    "artículo 40 de la Ley 29733, Ley de Protección de Datos Personales",
                )],
                None,
            )
            .unwrap();
        assert_eq!(cited(&report), vec![("LEY-29733", "40")]);

        // A norm written out by kind and number is the one the catalog lists under that
        // number: D.S. 004-2019-TR is not the D.S. 004-2019-JUS the index holds.
        let report = store
            .verify_citations("Conforme al artículo 4 del Decreto Supremo N° 004-2019-TR.")
            .unwrap();
        assert!(cited(&report).is_empty() && report.issues.is_empty());
        assert_eq!(report.unchecked.len(), 1);
        assert_eq!(report.unchecked[0].reason, "norm_not_in_index");
        let report = store
            .verify_citations("Conforme al artículo 5 del Decreto Supremo N° 004-2019-JUS.")
            .unwrap();
        assert_eq!(cited(&report), vec![("DS-004-2019-JUS", "5")]);

        // The tools say the same thing.
        let call = |tool: &str, args: serde_json::Value| -> serde_json::Value {
            let response = handle_request(
                &store,
                &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}}),
            )
            .unwrap();
            serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
        };
        let resolved = call("resolve_norm", json!({"query": "Ley 30933"}));
        assert_eq!(resolved["count"], 0);
        assert_eq!(resolved["catalog"]["status"], "listed");
        assert_eq!(resolved["catalog"]["norms"][0]["spij_id"], "H1233998");
        let article = call("get_article", json!({"law": "Ley 28677", "article": "3"}));
        assert_eq!(article["reason"], "norm_without_text");
        assert_eq!(article["norm"]["fund"], "historico");
        let article = call("get_article", json!({"law": "Decreto Legislativo 9999", "article": "1"}));
        assert_eq!(article["reason"], "norm_not_listed");
        assert_eq!((article["last_number"].as_i64(), article["as_of"].as_str()), (Some(1700), Some("2026-12-14")));
        // A failure that is not about the norm stays a failure.
        let response = handle_request(
            &store,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": {"name": "get_article", "arguments": {"law": "Ley 29733", "article": " "}}}),
        )
        .unwrap();
        assert!(!response.to_string().contains("norm_without_text"));
        // A number the catalog cannot settle gets an answer too, not an error.
        let article = call("get_article", json!({"law": "Decreto Legislativo 1300", "article": "1"}));
        assert_eq!((article["status"].as_str(), article["reason"].as_str()), (Some("unverifiable"), Some("norm_not_in_index")));
        assert_eq!(call("resolve_norm", json!({"query": "Decreto Legislativo 1300"}))["catalog"]["status"], "undetermined");

        // Coverage counts every indexed norm, including the ones SPIJ's listing did not bring.
        let coverage = store.coverage().unwrap();
        assert_eq!(coverage.with_text, 85);
        // Of the 85 indexed norms, the listing brought Ley 29733.
        assert_eq!(coverage.cataloged, listed_norms + 85 - 1);

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn says_a_law_number_does_not_exist_once_its_whole_series_is_cataloged() {
        use crate::CatalogLookup;

        let (store, db_path, _) = build_cataloged_store(
            "series",
            &["LEY", "LEY ORGANICA", "LEY DE REFORMA CONSTITUCIONAL", "DECRETO LEY", "RESOLUCION LEGISLATIVA"],
        );
        assert_eq!(
            store.catalog_lookup("Ley 99999"),
            CatalogLookup::NotListed {
                kind: "LEY".to_string(),
                number: "99999".to_string(),
                last_number: 33500,
                as_of: "2026-12-14".to_string(),
            }
        );
        // A law passed after the catalog was fetched is not one that does not exist.
        assert_eq!(
            store.catalog_lookup("Ley 33550"),
            CatalogLookup::Undetermined {
                kind: "LEY".to_string(),
                number: "33550".to_string(),
                as_of: "2026-12-14".to_string(),
            }
        );
        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn an_index_without_a_catalog_answers_as_before() {
        use crate::CatalogLookup;

        let (store, db_path) = build_test_store("nocatalog");
        assert_eq!(store.catalog_lookup("Ley 30933"), CatalogLookup::Unknown);
        assert!(store.get_article("Ley 30933", "5").is_err());
        assert!(store.coverage().is_err());
        // Without a catalog, a norm written out by kind and number is not looked up at all.
        let report = store
            .verify_citations("Conforme al artículo 4 del Decreto Supremo N° 004-2019-TR.")
            .unwrap();
        assert!(cited(&report).is_empty() && report.issues.is_empty());
        assert_eq!(report.unchecked[0].reason, "norm_not_identified");
        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn search_finds_articles_from_questions_written_in_plain_words() {
        // Any word may match, stopwords and one-letter tokens are dropped, accents are folded.
        assert_eq!(
            crate::store::build_fts_query("¿En qué plazo se apela la sentencia?"),
            "\"plazo\"* OR \"se\"* OR \"apela\"* OR \"sentencia\"*"
        );
        assert_eq!(crate::store::build_fts_query("de la en"), "");

        // The test snapshot carries no article text, so ranking is checked on the built index.
        let real_db = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("data/lex7.sqlite");
        if !real_db.exists() {
            return;
        }
        let store = LexStore::open(&real_db).unwrap();

        // A lawyer's wording that matches no single article word for word.
        let hits = store.search_articles("rechazo liminar apelación amparo", None, 5).unwrap();
        assert_eq!((hits[0].law_id.as_str(), hits[0].art_num.as_str()), ("LEY-31307", "6"));

        let hits = store
            .search_articles("en qué plazo puedo pedir la anulación del laudo", Some("Ley de Arbitraje"), 5)
            .unwrap();
        assert!(hits.iter().all(|h| h.law_id == "DL-1071"));
        assert!(hits.iter().any(|h| h.art_num == "64"));

        // Exact keywords still rank the article they name first.
        let hits = store.search_articles("cosa juzgada fraudulenta", None, 3).unwrap();
        assert_eq!((hits[0].law_id.as_str(), hits[0].art_num.as_str()), ("RM-010-93-JUS", "178"));

        assert!(store.search_articles("de la en", None, 5).unwrap().is_empty());
    }
}
