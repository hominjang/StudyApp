use super::*;
use serde_json::json;

// 모든 값은 직접 만든 가상 자료다.
pub(super) fn short(id: &str, answer: &str) -> DraftItem {
    DraftItem {
        id: id.into(),
        question: format!("Synthetic {id}"),
        criteria: Criteria::ShortAnswer {
            answer: answer.into(),
            accepted_answers: Vec::new(),
        },
        supplement: Map::new(),
        had_supplement: false,
        extra: Map::new(),
    }
}
pub(super) fn draft(items: Vec<DraftItem>) -> Draft {
    Draft {
        base_version: None,
        dataset_id: "synthetic".into(),
        title: "Synthetic".into(),
        items,
        dataset_metadata: None,
        learning_links: Vec::new(),
        extra_learning: Map::new(),
        extra_supplement: Map::new(),
    }
}
fn descriptive(id: &str) -> DraftItem {
    DraftItem {
        criteria: Criteria::Descriptive {
            reference_answer: "Synthetic reference\r\nsecond line".into(),
            key_points: vec!["Synthetic point".into()],
        },
        ..short(id, "unused")
    }
}
fn link(from: &str, to: &str) -> LearningLink {
    serde_json::from_value(
        json!({"item_id":from,"prerequisites":[{"dataset_id":"synthetic","item_id":to}]}),
    )
    .unwrap()
}
fn codes(report: &Report) -> Vec<(String, &'static str)> {
    report
        .errors
        .iter()
        .map(|i| (i.path.clone(), i.code))
        .collect()
}

#[test]
fn every_build_is_2_0_with_types_and_a_link_list() {
    let mut d = draft(vec![short("a", "alpha")]);
    d.base_version = Some("1.0".into());
    let out = build(&d).unwrap();
    assert_eq!(out.version, "2.0");
    assert!(out.learning.contains("\"type\": \"short_answer\""));
    assert!(out.learning.contains("\"schema_version\": \"2.0\""));
    // 2.0 보충 파일은 항상 쓰며 빈 learning_links로 마지막 연결 삭제도 전달한다.
    let supplement: Value = serde_json::from_str(out.supplement.as_deref().unwrap()).unwrap();
    assert_eq!(supplement["learning_links"], json!([]));
    d.items.push(descriptive("b"));
    d.learning_links.push(link("b", "a"));
    let again = read_package(&build(&d).unwrap().learning, build(&d).unwrap().supplement.as_deref()).unwrap();
    assert_eq!(again.learning_links.len(), 1);
    assert_eq!(validate(&d).version, "2.0");
}

#[test]
fn validation_collects_every_error_with_field_paths() {
    let mut d = draft(vec![short("a", "one two three four five"), descriptive("b"), short("a", "x")]);
    if let Criteria::ShortAnswer {
        accepted_answers, ..
    } = &mut d.items[0].criteria
    {
        accepted_answers.extend([String::from("ok"), String::from(" edge")]);
    }
    if let Criteria::Descriptive { key_points, .. } = &mut d.items[1].criteria {
        key_points.clear();
    }
    d.items[1].question = "\u{3000}".into();
    d.items[1].supplement.insert("tags".into(), json!("not-a-list"));
    d.learning_links = vec![link("a", "a"), link("b", "missing"), link("inactive", "missing")];
    let report = validate(&d);
    assert_eq!(report.version, "2.0");
    assert_eq!(
        codes(&report),
        vec![
            ("items[0].answer".into(), "too_many_words"),
            ("items[0].accepted_answers[1]".into(), "edge_whitespace"),
            ("items[1].question".into(), "required"),
            ("items[1].key_points".into(), "required"),
            ("items[1].supplement.tags".into(), "invalid_type"),
            ("items[2].id".into(), "duplicate_id"),
            ("learning_links[0].prerequisites[0]".into(), "self_reference"),
            ("learning_links[1].prerequisites[0]".into(), "missing_target"),
        ]
    );
    let line = draft(vec![short("a", "alpha\nbeta")]);
    assert_eq!(codes(&validate(&line)), vec![("items[0].answer".into(), "line_break")]);
    let ok = draft(vec![short("a", "one two three four")]);
    let report = validate(&ok);
    assert!(report.errors.is_empty() && report.warnings.is_empty());
}

#[test]
fn unused_legacy_fields_are_reported_and_left_out_of_2_0_output() {
    let legacy = json!({"schema_version":"1.0","dataset_id":"synthetic","title":"T","legacy_top":"x",
        "items":[{"id":"a","question":"Q","answer":"alpha","legacy_note":{"nested":[1,2]}}]});
    let d = read_package(&legacy.to_string(), None).unwrap();
    assert_eq!(d.items[0].extra.len(), 1);
    let report = validate(&d);
    assert!(report.errors.is_empty());
    assert_eq!(
        report.warnings,
        vec![issue("items[0].extra", "dropped_field"), issue("extra_learning", "dropped_field")]
    );
    let out = build(&d).unwrap();
    assert!(!out.learning.contains("legacy_note") && !out.learning.contains("legacy_top"));
}

#[test]
fn supplement_output_separates_absent_cleared_and_filled_entries() {
    let mut d = draft(vec![short("absent", "a"), short("cleared", "b"), short("filled", "c")]);
    d.items[1].had_supplement = true;
    d.items[2].supplement.insert("explanation".into(), json!("Synthetic\r\nline"));
    d.items[2].supplement.insert(
        "source_refs".into(),
        json!([{"dataset_id":"Raw Source 01","item_id":"Q 7","extra":{"deep":true}}]),
    );
    d.dataset_metadata = Some(json!({"language":"synthetic"}));
    let out = build(&d).unwrap();
    let supplement: Value = serde_json::from_str(out.supplement.as_deref().unwrap()).unwrap();
    assert_eq!(
        supplement["items"],
        json!([
            {"id":"cleared"},
            {"id":"filled","explanation":"Synthetic\r\nline","source_refs":[{"dataset_id":"Raw Source 01","item_id":"Q 7","extra":{"deep":true}}]}
        ])
    );
    let again = read_package(&out.learning, out.supplement.as_deref()).unwrap();
    assert!(!again.items[0].had_supplement);
    assert!(again.items[1].had_supplement && again.items[1].supplement.is_empty());
    assert_eq!(again.items[2].supplement, d.items[2].supplement);
    assert_eq!(build(&again).unwrap(), out);
    assert!(out.learning.ends_with("}\n") && !out.learning.contains('\r'));
}

#[test]
fn reader_accepts_content_errors_but_rejects_unrepresentable_structure() {
    let five = json!({"schema_version":"2.0","dataset_id":"synthetic","title":"Synthetic","items":[{"type":"short_answer","id":"a","question":"Q","answer":"one two three four five"}]});
    let d = read_package(&five.to_string(), None).unwrap();
    assert_eq!(codes(&validate(&d)), vec![("items[0].answer".into(), "too_many_words")]);
    let unknown = json!({"schema_version":"2.0","dataset_id":"synthetic","title":"T","items":[{"type":"essay","id":"a","question":"Q"}]});
    assert_eq!(read_package(&unknown.to_string(), None).unwrap_err().field_path.as_deref(), Some("items[0].type"));
    let legacy_mixed = json!({"schema_version":"1.0","dataset_id":"synthetic","title":"T","items":[{"id":"a","question":"Q","answer":"x","key_points":[]}]});
    assert!(read_package(&legacy_mixed.to_string(), None).is_err());
    let learning = json!({"schema_version":"2.0","dataset_id":"synthetic","title":"T","items":[{"type":"short_answer","id":"a","question":"Q","answer":"x"}]}).to_string();
    let orphan = json!({"schema_version":"2.0","dataset_id":"synthetic","items":[{"id":"zz"}]}).to_string();
    assert_eq!(read_package(&learning, Some(&orphan)).unwrap_err().field_path.as_deref(), Some("supplement.items[0].id"));
    let other = json!({"schema_version":"2.0","dataset_id":"other","items":[]}).to_string();
    assert!(read_package(&learning, Some(&other)).is_err());
    assert!(read_package("{not json", None).is_err());
    assert_eq!(read_package("{\"schema_version\":\"3.0\"}", None).unwrap_err().code, "UnsupportedFormat");
    let error = read_package(&learning, Some("[1]")).unwrap_err();
    assert!(!error.message.contains('x'));
}

#[test]
fn inactive_links_are_kept_and_only_editable_links_are_checked() {
    let mut d = draft(vec![short("a", "alpha")]);
    d.base_version = Some("2.0".into());
    d.learning_links = vec![link("gone", "also-gone")];
    let report = validate(&d);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let out = build(&d).unwrap();
    let again = read_package(&out.learning, out.supplement.as_deref()).unwrap();
    assert_eq!(again.learning_links.len(), 1);
    assert_eq!(again.learning_links[0].item_id, "gone");
}

fn registered() -> Draft {
    let mut d = draft(vec![with_explanation(short("a", "alpha"), "note"), descriptive("b")]);
    d.dataset_id = "synthetic".into();
    d
}
fn with_explanation(mut item: DraftItem, text: &str) -> DraftItem {
    item.supplement.insert("explanation".into(), json!(text));
    item.had_supplement = true;
    item
}
fn edit(item: &str, question: &str, criteria: Criteria, explanation: Option<&str>) -> inline::InlineEdit {
    inline::InlineEdit {
        expected_hash: String::new(),
        dataset_id: "synthetic".into(),
        item_id: item.into(),
        question: question.into(),
        criteria,
        explanation: explanation.map(str::to_owned),
    }
}
fn answer(text: &str) -> Criteria {
    Criteria::ShortAnswer { answer: text.into(), accepted_answers: vec!["Alias".into()] }
}

#[test]
fn inline_edit_changes_only_the_target_item_and_keeps_other_supplement_fields() {
    let mut file = registered();
    file.items[0].supplement.insert("source_refs".into(), json!([{"dataset_id":"Raw","item_id":"Q"}]));
    let db = {
        let mut d = file.clone();
        d.items[0].supplement.remove("source_refs");
        d
    };
    inline::apply(&mut file, &db, &edit("a", "Synthetic fixed", answer("alpha fixed"), Some("new note"))).unwrap();
    assert_eq!(file.items[0].question, "Synthetic fixed");
    assert_eq!(file.items[0].criteria, answer("alpha fixed"));
    assert_eq!(file.items[0].supplement["explanation"], json!("new note"));
    assert!(file.items[0].supplement.contains_key("source_refs"));
    assert_eq!(file.items[1].question, "Synthetic b");
    inline::apply(&mut file.clone(), &file.clone(), &edit("a", "Q", answer("x"), None)).unwrap();
    let mut cleared = file.clone();
    inline::apply(&mut cleared, &file, &edit("a", "Q", answer("x"), Some(""))).unwrap();
    assert!(!cleared.items[0].supplement.contains_key("explanation"));
    assert!(cleared.items[0].had_supplement);
}

#[test]
fn inline_edit_refuses_diverged_missing_or_type_changing_items() {
    let file = registered();
    let mut db = file.clone();
    db.items[0].question = "Edited only in the app".into();
    let code = |file: &Draft, db: &Draft, e: inline::InlineEdit| inline::apply(&mut file.clone(), db, &e).unwrap_err().code;
    assert_eq!(code(&file, &db, edit("a", "Q", answer("x"), None)), "SourceDiverged");
    let mut db_note = file.clone();
    db_note.items[0].supplement.insert("explanation".into(), json!("app note"));
    assert_eq!(code(&file, &db_note, edit("a", "Q", answer("x"), None)), "SourceDiverged");
    assert_eq!(code(&file, &file, edit("missing", "Q", answer("x"), None)), "ItemNotInSource");
    assert_eq!(code(&file, &file, edit("b", "Q", answer("x"), None)), "ValidationError");
    let mut other = file.clone();
    other.dataset_id = "other".into();
    assert_eq!(code(&other, &file, edit("a", "Q", answer("x"), None)), "DatasetMismatch");
}

#[test]
fn invalid_or_duplicate_ids_are_replaced_and_links_follow() {
    let mut d = draft(vec![short("Bad Id", "a"), short("ok", "b"), short("ok", "c")]);
    d.dataset_id = "Not Valid".into();
    d.learning_links = vec![serde_json::from_value(json!({"item_id":"ok","prerequisites":[{"dataset_id":"Not Valid","item_id":"Bad Id"}]})).unwrap()];
    assert_eq!(repair_ids(&mut d), 3);
    assert!(d.dataset_id.starts_with("d-") && is_valid_id(&d.dataset_id));
    assert!(d.items[0].id.starts_with("q-") && d.items[1].id == "ok" && d.items[2].id.starts_with("q-"));
    let target = &d.learning_links[0].prerequisites[0];
    assert_eq!((target.dataset_id.as_str(), target.item_id.as_str()), (d.dataset_id.as_str(), d.items[0].id.as_str()));
    assert!(validate(&d).errors.is_empty());
    assert_eq!(repair_ids(&mut d), 0);
}
