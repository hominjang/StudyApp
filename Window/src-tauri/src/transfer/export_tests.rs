use super::tests::fixture;
use super::*;
use crate::{authoring, runtime_store::RuntimeStore};
use serde_json::json;

// 임시 DB와 직접 만든 가상 자료만 사용한다.
fn import(s: &mut RuntimeStore, learning: Value, supplement: Option<Value>) -> ImportResult {
    let mut state = ImportState::default();
    let (db, v) = s.transfer_connection();
    let preview = state
        .preview(
            db,
            v,
            ImportRequest {
                learning_json: learning.to_string(),
                supplement_json: supplement.map(|v| v.to_string()),
            },
        )
        .unwrap();
    let (db, v) = s.transfer_connection();
    state.apply(db, v, &preview.token).unwrap()
}
fn reimport_changed(s: &mut RuntimeStore, draft: &authoring::Draft) -> bool {
    let out = authoring::build(draft).unwrap();
    let mut state = ImportState::default();
    let (db, v) = s.transfer_connection();
    state
        .preview(
            db,
            v,
            ImportRequest {
                learning_json: out.learning,
                supplement_json: out.supplement,
            },
        )
        .unwrap()
        .changed
}
fn exported(s: &mut RuntimeStore, id: &str) -> authoring::Draft {
    let (db, v) = s.transfer_connection();
    let export = export_dataset(db, id, v).unwrap();
    authoring::draft_from_export(id, v, export)
}
fn count(s: &mut RuntimeStore, sql: &str) -> i64 {
    s.transfer_connection().0.query_row(sql, [], |r| r.get(0)).unwrap()
}

/// 활성/비활성 문항, 빈 payload 행, 보충 행 없는 문항, 비활성 출발 연결이 섞인 DB 2 자료.
fn mixed_v2(s: &mut RuntimeStore) {
    let items = |with_b: bool| {
        let mut items = vec![
            json!({"type":"short_answer","id":"a","question":"Synthetic A","answer":"alpha","accepted_answers":["Alpha"]}),
            json!({"type":"descriptive","id":"c","question":"Synthetic C","reference_answer":"Synthetic\r\nreference","key_points":["Point"]}),
            json!({"type":"short_answer","id":"d","question":"Synthetic D","answer":"delta"}),
        ];
        if with_b {
            items.insert(1, json!({"type":"short_answer","id":"b","question":"Synthetic B","answer":"beta"}));
        }
        json!({"schema_version":"2.0","dataset_id":"mixed","title":"Synthetic mixed","items":items})
    };
    let links = json!([
        {"item_id":"a","prerequisites":[{"dataset_id":"mixed","item_id":"d"}],"stage":"understanding"},
        {"item_id":"b","prerequisites":[{"dataset_id":"mixed","item_id":"a"}]}
    ]);
    import(s, items(true), Some(json!({"schema_version":"2.0","dataset_id":"mixed","dataset_metadata":{"language":"synthetic"},
        "items":[{"id":"a","explanation":"Synthetic\r\nnote","source_refs":[{"dataset_id":"Raw 1","item_id":"Q 1","note":{"deep":[1]}}],"custom":true},{"id":"b","example":"inactive later"},{"id":"c"}],
        "learning_links":links.clone()})));
    // b를 빼고 갱신해 비활성으로 만든다. 연결 목록은 그대로 다시 준다.
    import(s, items(false), Some(json!({"schema_version":"2.0","dataset_id":"mixed","items":[],"learning_links":links})));
}

#[test]
fn exporting_registered_v2_data_and_reimporting_is_a_strict_no_op() {
    let (_root, _paths, mut s) = fixture(2);
    mixed_v2(&mut s);
    let draft = exported(&mut s, "mixed");
    assert_eq!(draft.base_version.as_deref(), Some("2.0"));
    let ids: Vec<&str> = draft.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["a", "c", "d"]);
    assert!(draft.items[0].had_supplement && draft.items[0].supplement.contains_key("custom"));
    assert!(draft.items[1].had_supplement && draft.items[1].supplement.is_empty());
    assert!(!draft.items[2].had_supplement);
    assert_eq!(draft.learning_links.len(), 2, "비활성 출발 연결도 내보낸다");
    assert_eq!(draft.dataset_metadata, Some(json!({"language":"synthetic"})));
    assert!(authoring::validate(&draft).errors.is_empty());
    let before = count(&mut s, "SELECT COUNT(*) FROM supplements");
    assert!(!reimport_changed(&mut s, &draft));
    assert_eq!(count(&mut s, "SELECT COUNT(*) FROM supplements"), before);
}

#[test]
fn clearing_supplements_and_the_last_links_reaches_the_database() {
    let (_root, _paths, mut s) = fixture(2);
    mixed_v2(&mut s);
    let mut draft = exported(&mut s, "mixed");
    draft.items[0].supplement.clear();
    draft.learning_links.clear();
    assert!(reimport_changed(&mut s, &draft));
    let out = authoring::build(&draft).unwrap();
    import(&mut s, serde_json::from_str(&out.learning).unwrap(), out.supplement.map(|t| serde_json::from_str(&t).unwrap()));
    assert_eq!(count(&mut s, "SELECT COUNT(*) FROM supplements WHERE item_id='a' AND payload_json='{}'"), 1);
    assert_eq!(count(&mut s, "SELECT COUNT(*) FROM item_learning_links WHERE dataset_id='mixed'"), 0);
    // 비활성 b의 보충 행은 그대로 남는다.
    assert_eq!(count(&mut s, "SELECT COUNT(*) FROM supplements WHERE item_id='b'"), 1);
    let again = exported(&mut s, "mixed");
    assert!(!reimport_changed(&mut s, &again));
}

#[test]
fn legacy_database_exports_its_items_for_the_2_0_editor() {
    let (_root, _paths, mut s) = fixture(1);
    import(&mut s, json!({"schema_version":"1.0","dataset_id":"legacy","title":"Synthetic","items":[{"id":"a","question":"Q","answer":"alpha","accepted_answers":["Alpha"]},{"id":"b","question":"Q2","answer":"beta"}]}),
        Some(json!({"schema_version":"1.0","dataset_id":"legacy","items":[{"id":"a","explanation":"Synthetic"}]})));
    let draft = exported(&mut s, "legacy");
    assert_eq!(draft.base_version.as_deref(), Some("1.0"));
    // 편집기는 항상 2.0으로 쓴다. DB 1은 시작 시 최신 저장소로 전환되므로 여기서 다시 가져오지 않는다.
    assert_eq!(authoring::build(&draft).unwrap().version, "2.0");
    assert!(draft.items[0].had_supplement && !draft.items[1].had_supplement);
    let (db, v) = s.transfer_connection();
    assert_eq!(export_dataset(db, "missing", v).err().unwrap().code, "NotFound");
}

/// 자료 학습 수정과 같은 순서: 원본 파일을 백업 후 고치고 같은 내용을 앱에 반영한다.
#[test]
fn inline_edit_updates_the_source_file_and_the_database_without_touching_exams() {
    let (root, _paths, mut s) = fixture(2);
    mixed_v2(&mut s);
    let file = root.path().join("mixed.json");
    let mut files = crate::authoring::files::EditorFiles::default();
    let start = exported(&mut s, "mixed");
    let attached = files.attach(file.clone()).unwrap();
    files.save(&attached.session_id, &start).unwrap();
    let exams_before = count(&mut s, "SELECT COUNT(*) FROM exam_responses");
    let registered = exported(&mut s, "mixed");
    let mut opened = files.open(file.clone()).unwrap();
    let edit = crate::authoring::inline::InlineEdit {
        expected_hash: String::new(),
        dataset_id: "mixed".into(),
        item_id: "a".into(),
        question: "Synthetic A fixed".into(),
        criteria: Criteria::ShortAnswer { answer: "alpha".into(), accepted_answers: vec!["Alpha".into(), "ALPHA".into()] },
        explanation: None,
    };
    crate::authoring::inline::apply(&mut opened.draft, &registered, &edit).unwrap();
    let saved = files.save(&opened.session_id, &opened.draft).unwrap();
    assert_eq!(saved.backups.len(), 2);
    import(&mut s, serde_json::from_str(&saved.learning_json).unwrap(), saved.supplement_json.map(|t| serde_json::from_str(&t).unwrap()));
    let after = exported(&mut s, "mixed");
    assert_eq!(after.items[0].question, "Synthetic A fixed");
    assert!(!after.items[0].supplement.contains_key("explanation"));
    assert!(after.items[0].supplement.contains_key("custom"), "다른 보충 필드는 보존");
    assert_eq!(after.learning_links.len(), 2, "비활성 출발 연결도 보존");
    assert_eq!(count(&mut s, "SELECT COUNT(*) FROM exam_responses"), exams_before);
    // 파일과 앱이 다시 같으므로 다음 수정도 가능하다.
    let mut again = files.open(file).unwrap();
    assert!(crate::authoring::inline::apply(&mut again.draft, &after, &edit).is_ok());
}
