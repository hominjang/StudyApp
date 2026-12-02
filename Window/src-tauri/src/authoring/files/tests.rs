use super::*;
use crate::authoring::{tests::draft, tests::short, DraftItem};
use serde_json::{json, Value};

// 임시 폴더와 가상 자료만 사용한다.
const FILE: &str = "synthetic.json";
const SUPPLEMENT: &str = "synthetic.supplement.json";
fn names() -> Names {
    Names::of(FILE).unwrap()
}
fn journal(dir: &Path) -> PathBuf {
    dir.join(VERSION_DIR).join(names().journal())
}
fn folder() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}
fn bytes(dir: &Path, name: &str) -> Option<Vec<u8>> {
    fs::read(dir.join(name)).ok()
}
fn listing(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}
fn backups(dir: &Path) -> Vec<String> {
    let path = dir.join(VERSION_DIR);
    if !path.exists() {
        return Vec::new();
    }
    listing(&path)
}
fn with_note(mut item: DraftItem, note: &str) -> DraftItem {
    item.supplement.insert("explanation".into(), json!(note));
    item
}
/// 새 파일에 첫 저장을 하고 같은 편집기에서 다시 연다.
fn saved(dir: &Path) -> (EditorFiles, String, Draft) {
    let mut files = EditorFiles::default();
    let attached = files.attach(dir.join(FILE)).unwrap();
    assert!(!attached.has_learning);
    let d = draft(vec![with_note(short("a", "alpha"), "first"), short("b", "beta")]);
    let outcome = files.save(&attached.session_id, &d).unwrap();
    assert_eq!(outcome.status, "saved");
    assert!(outcome.backups.is_empty());
    let opened = files.open(dir.join(FILE)).unwrap();
    (files, opened.session_id, opened.draft)
}
fn crash_at(step: Step) -> impl FnMut(Step) -> AppResult<()> {
    move |now| {
        if now == step {
            Err(AppError::new(CRASH, "synthetic crash", false))
        } else {
            Ok(())
        }
    }
}
fn changed(mut d: Draft) -> Draft {
    d.items[1] = with_note(short("b", "beta two"), "second");
    d
}
fn clean(dir: &Path) -> Vec<String> {
    vec![FILE.into(), SUPPLEMENT.into(), VERSION_DIR.into()]
        .into_iter()
        .filter(|n| dir.join(n).exists())
        .collect()
}

#[test]
fn names_pair_each_learning_file_with_its_supplement() {
    assert_eq!(Names::of("Synthetic Notes.json").unwrap().list(), ["Synthetic Notes.json", "Synthetic Notes.supplement.json"]);
    assert_eq!(Names::of("learning.json").unwrap().list(), ["learning.json", "supplement.json"]);
    assert_eq!(names().journal(), ".synthetic.save-pending.json");
    for bad in ["x.supplement.json", "notes.txt", ".hidden.json", ".json", "a/b.json"] {
        assert!(Names::of(bad).is_err(), "{bad}");
    }
    assert_eq!(suggested_name("  가상 자료: 1/2  "), "가상 자료_ 1_2.json");
    assert_eq!(suggested_name(""), "내 학습 자료.json");
    assert_eq!(suggested_name("x.supplement"), "내 학습 자료.json");
}

#[test]
fn first_save_then_backup_on_overwrite_and_reopen_matches() {
    let dir = folder();
    let (mut files, session, d) = saved(dir.path());
    let original = bytes(dir.path(), FILE).unwrap();
    let next = changed(d);
    let outcome = files.save(&session, &next).unwrap();
    assert_eq!(outcome.status, "saved");
    assert_eq!(outcome.backups.len(), 2);
    let names = backups(dir.path());
    let learning_backup = names.iter().find(|n| n.starts_with("synthetic_")).unwrap();
    assert!(valid_backup(FILE, learning_backup));
    assert!(names.iter().any(|n| n.starts_with("synthetic.supplement_")));
    assert_eq!(bytes(&dir.path().join(VERSION_DIR), learning_backup).unwrap(), original);
    assert!(!journal(dir.path()).exists());
    assert_eq!(listing(dir.path()), clean(dir.path()));
    let reopened = files.open(dir.path().join(FILE)).unwrap();
    assert_eq!(build(&reopened.draft).unwrap(), build(&next).unwrap());
}

#[test]
fn two_datasets_in_one_folder_keep_separate_backups_and_records() {
    let dir = folder();
    let (mut files, session, d) = saved(dir.path());
    let other = files.attach(dir.path().join("other.json")).unwrap();
    let mut second = draft(vec![short("x", "xray")]);
    second.dataset_id = "other-synthetic".into();
    files.save(&other.session_id, &second).unwrap();
    files.save(&session, &changed(d)).unwrap();
    assert!(backups(dir.path()).iter().all(|n| n.starts_with("synthetic")));
    let reopened = files.open(dir.path().join("other.json")).unwrap();
    assert_eq!(reopened.draft.dataset_id, "other-synthetic");
    assert!(dir.path().join("other.supplement.json").exists());
}

#[test]
fn same_second_backups_get_a_new_suffix_and_never_overwrite() {
    let dir = folder();
    fs::create_dir(dir.path().join(VERSION_DIR)).unwrap();
    let stamp = "2026-11-27_101500";
    assert_eq!(pick_backup_suffix(dir.path(), &names(), stamp), "");
    fs::write(dir.path().join(VERSION_DIR).join(format!("synthetic.supplement_{stamp}.json")), "x").unwrap();
    assert_eq!(pick_backup_suffix(dir.path(), &names(), stamp), "_2");
    fs::write(dir.path().join(VERSION_DIR).join(format!("synthetic_{stamp}_2.json")), "x").unwrap();
    assert_eq!(pick_backup_suffix(dir.path(), &names(), stamp), "_3");
    assert!(valid_backup(FILE, &format!("synthetic_{stamp}_3.json")));
    for bad in ["synthetic_2026-11-27_1015.json", "synthetic_x.json", "../synthetic_2026-11-27_101500.json", "synthetic_2026-11-27_101500_1.json", "synthetic.supplement_2026-11-27_101500.json"] {
        assert!(!valid_backup(FILE, bad), "{bad}");
    }
}

#[test]
fn unchanged_save_keeps_hand_formatted_bytes_and_makes_no_backup() {
    let dir = folder();
    let hand = "{ \"schema_version\": \"1.0\", \"title\": \"Synthetic\", \"dataset_id\": \"synthetic\",\r\n  \"items\": [ {\"question\": \"Synthetic a\", \"id\": \"a\", \"answer\": \"alpha\"} ] }";
    fs::write(dir.path().join("legacy.json"), format!("\u{feff}{hand}")).unwrap();
    let mut files = EditorFiles::default();
    let opened = files.open(dir.path().join("legacy.json")).unwrap();
    let outcome = files.save(&opened.session_id, &opened.draft).unwrap();
    assert_eq!(outcome.status, "unchanged");
    assert_eq!(bytes(dir.path(), "legacy.json").unwrap(), format!("\u{feff}{hand}").into_bytes());
    assert!(backups(dir.path()).is_empty());
    assert!(outcome.learning_json.contains("\"schema_version\": \"2.0\""));
}

#[test]
fn external_change_and_other_dataset_are_never_overwritten() {
    let dir = folder();
    let (mut files, session, d) = saved(dir.path());
    fs::write(dir.path().join(FILE), b"{\"edited\":true}").unwrap();
    let error = files.save(&session, &changed(d.clone())).unwrap_err();
    assert_eq!(error.code, "FileConflict");
    assert_eq!(bytes(dir.path(), FILE).unwrap(), b"{\"edited\":true}");

    let other = folder();
    let mut foreign = d.clone();
    foreign.dataset_id = "foreign".into();
    let mut setup = EditorFiles::default();
    let a = setup.attach(other.path().join(FILE)).unwrap();
    setup.save(&a.session_id, &foreign).unwrap();
    let before = bytes(other.path(), FILE);
    let attached = files.attach(other.path().join(FILE)).unwrap();
    assert_eq!(attached.existing_dataset_id.as_deref(), Some("foreign"));
    assert_eq!(files.save(&attached.session_id, &d).unwrap_err().code, "DatasetMismatch");
    assert_eq!(bytes(other.path(), FILE), before);
    assert_eq!(files.save("missing", &d).unwrap_err().code, "SessionExpired");
}

#[test]
fn backup_failure_stops_before_any_replacement() {
    let dir = folder();
    let (mut files, session, d) = saved(dir.path());
    let before = (bytes(dir.path(), FILE), bytes(dir.path(), SUPPLEMENT));
    fs::remove_dir_all(dir.path().join(VERSION_DIR)).unwrap();
    fs::write(dir.path().join(VERSION_DIR), b"not a folder").unwrap();
    assert!(files.save(&session, &changed(d)).is_err());
    assert_eq!((bytes(dir.path(), FILE), bytes(dir.path(), SUPPLEMENT)), before);
    assert_eq!(listing(dir.path()), clean(dir.path()));
}

#[test]
fn failed_second_replacement_is_rolled_back_in_process() {
    let dir = folder();
    let (mut files, session, d) = saved(dir.path());
    let before = (bytes(dir.path(), FILE), bytes(dir.path(), SUPPLEMENT));
    let mut fail = |step: Step| {
        if step == Step::AfterFirstReplace {
            Err(io_failure())
        } else {
            Ok(())
        }
    };
    let error = files.save_with(&session, &changed(d.clone()), &mut fail).unwrap_err();
    assert_eq!(error.code, "FileWriteFailure");
    assert_eq!((bytes(dir.path(), FILE), bytes(dir.path(), SUPPLEMENT)), before);
    assert!(!journal(dir.path()).exists());
    assert_eq!(listing(dir.path()), clean(dir.path()));
    assert_eq!(files.save(&session, &changed(d)).unwrap().status, "saved");
}

#[test]
fn crash_between_replacements_is_rolled_back_on_next_open_and_is_repeatable() {
    let dir = folder();
    let (mut files, session, d) = saved(dir.path());
    let before = (bytes(dir.path(), FILE), bytes(dir.path(), SUPPLEMENT));
    let error = files
        .save_with(&session, &changed(d), &mut crash_at(Step::AfterFirstReplace))
        .unwrap_err();
    assert_eq!(error.code, CRASH);
    assert!(journal(dir.path()).exists());
    assert_ne!(bytes(dir.path(), FILE), before.0);
    let mut restarted = EditorFiles::default();
    let opened = restarted.open(dir.path().join(FILE)).unwrap();
    assert_eq!(opened.recovered, Some("rolled_back"));
    assert_eq!((bytes(dir.path(), FILE), bytes(dir.path(), SUPPLEMENT)), before);
    assert!(!journal(dir.path()).exists());
    assert_eq!(listing(dir.path()), clean(dir.path()));
    assert_eq!(recover(dir.path(), &names()).unwrap(), None);
}

#[test]
fn recovery_resumes_after_an_interrupted_rollback() {
    let dir = folder();
    let (mut files, session, d) = saved(dir.path());
    let before = bytes(dir.path(), FILE).unwrap();
    let _ = files.save_with(&session, &changed(d), &mut crash_at(Step::AfterFirstReplace));
    // 복구가 학습 파일만 되돌린 뒤 멈춘 상태: 두 대상 모두 이전 내용이다.
    fs::write(dir.path().join(FILE), &before).unwrap();
    assert_eq!(recover(dir.path(), &names()).unwrap(), Some("not_applied"));
    assert!(!journal(dir.path()).exists());
}

#[test]
fn files_created_by_an_interrupted_first_save_are_removed() {
    let dir = folder();
    let mut files = EditorFiles::default();
    let attached = files.attach(dir.path().join(FILE)).unwrap();
    let d = draft(vec![with_note(short("a", "alpha"), "note")]);
    let _ = files.save_with(&attached.session_id, &d, &mut crash_at(Step::AfterFirstReplace));
    assert!(dir.path().join(FILE).exists());
    assert_eq!(recover(dir.path(), &names()).unwrap(), Some("rolled_back"));
    assert_eq!(listing(dir.path()), vec![VERSION_DIR]);
    assert!(backups(dir.path()).is_empty());
}

#[test]
fn unknown_content_or_damaged_backup_blocks_recovery_and_keeps_everything() {
    for damage in ["target", "backup", "missing"] {
        let dir = folder();
        let (mut files, session, d) = saved(dir.path());
        let _ = files.save_with(&session, &changed(d), &mut crash_at(Step::AfterFirstReplace));
        let backup = backups(dir.path()).into_iter().find(|n| n.starts_with("synthetic_")).unwrap();
        let backup_path = dir.path().join(VERSION_DIR).join(&backup);
        match damage {
            "target" => fs::write(dir.path().join(FILE), b"{}").unwrap(),
            "backup" => fs::write(&backup_path, b"{}").unwrap(),
            _ => fs::remove_file(dir.path().join(FILE)).unwrap(),
        }
        let snapshot = |p: &Path| (listing(p), bytes(p, FILE), bytes(p, SUPPLEMENT), backups(p));
        let before = snapshot(dir.path());
        let mut restarted = EditorFiles::default();
        let error = restarted.open(dir.path().join(FILE)).err().unwrap();
        assert_eq!(error.code, "RecoveryRequired", "{damage}");
        assert!(error.message.contains(FILE));
        assert_eq!(snapshot(dir.path()), before, "{damage}");
        assert!(journal(dir.path()).exists());
    }
}

#[test]
fn damaged_or_escaping_journals_are_refused_without_changes() {
    let dir = folder();
    let _ = saved(dir.path());
    let path = journal(dir.path());
    fs::write(&path, b"{\"body\":").unwrap();
    assert_eq!(recover(dir.path(), &names()).unwrap_err().code, "RecoveryRequired");
    assert_eq!(fs::read(&path).unwrap(), b"{\"body\":");
    for (name, temp) in [(FILE, "../outside.tmp"), (FILE, ".synthetic.json.not-a-uuid.tmp"), ("other.json", ".other.json.6b9b6f1e-3c1d-4f5e-9a7b-1c2d3e4f5a6b.tmp")] {
        let body = JournalBody {
            format: 1,
            targets: vec![JournalTarget {
                name: name.into(),
                previous_hash: None,
                new_hash: "0".into(),
                backup: None,
                temp: temp.into(),
            }],
        };
        let text = serde_json::to_vec(&Journal { checksum: checksum(&body).unwrap(), body }).unwrap();
        fs::write(&path, &text).unwrap();
        assert_eq!(recover(dir.path(), &names()).unwrap_err().code, "RecoveryRequired", "{name} {temp}");
        assert_eq!(fs::read(&path).unwrap(), text);
    }
    let tampered = json!({"body":{"format":1,"targets":[]},"checksum":"wrong"});
    fs::write(&path, tampered.to_string()).unwrap();
    assert_eq!(recover(dir.path(), &names()).unwrap_err().code, "RecoveryRequired");
}

#[test]
fn leftover_journal_after_cleanup_failure_is_cleared_by_the_next_save() {
    let dir = folder();
    let (mut files, session, d) = saved(dir.path());
    let mut fail = |step: Step| {
        if step == Step::BeforeJournalRemove {
            Err(io_failure())
        } else {
            Ok(())
        }
    };
    let first = changed(d);
    let outcome = files.save_with(&session, &first, &mut fail).unwrap();
    assert_eq!(outcome.status, "saved");
    assert!(outcome.journal_left);
    assert!(journal(dir.path()).exists());
    let mut second = first.clone();
    second.title = "Synthetic renamed".into();
    let next = files.save(&session, &second).unwrap();
    assert_eq!(next.recovered, Some("completed"));
    assert_eq!(next.status, "saved");
    assert!(!journal(dir.path()).exists());
    assert_eq!(listing(dir.path()), clean(dir.path()));
}

#[test]
fn every_save_writes_2_0_with_its_supplement_and_warns_about_a_1_0_catalog() {
    let parent = folder();
    fs::write(parent.path().join("catalog.json"), json!({"schema_version":"1.0","datasets":[]}).to_string()).unwrap();
    let dir = parent.path().join("synthetic");
    fs::create_dir(&dir).unwrap();
    let mut files = EditorFiles::default();
    let attached = files.attach(dir.join(FILE)).unwrap();
    let outcome = files.save(&attached.session_id, &draft(vec![short("a", "alpha")])).unwrap();
    assert_eq!(outcome.version, "2.0");
    assert_eq!(outcome.warnings, vec!["catalog_version"]);
    let supplement: Value = serde_json::from_slice(&bytes(&dir, SUPPLEMENT).unwrap()).unwrap();
    assert_eq!(supplement["learning_links"], json!([]));
    assert_eq!(supplement["items"], json!([]));
}

#[test]
fn source_book_remembers_saved_opened_and_imported_files() {
    let dir = folder();
    let book = dir.path().join("material-sources.json");
    let mut files = EditorFiles::new(book.clone());
    let attached = files.attach(dir.path().join(FILE)).unwrap();
    files.save(&attached.session_id, &draft(vec![short("a", "alpha")])).unwrap();
    assert_eq!(files.sources.lookup("synthetic"), Some(dir.path().join(FILE)));
    // 다시 시작해도 기록을 읽는다. 사라진 파일은 돌려주지 않는다.
    let mut restarted = SourceBook::at(book.clone());
    assert_eq!(restarted.lookup("synthetic"), Some(dir.path().join(FILE)));
    restarted.note_chosen("{\"synthetic\":1}", dir.path().join("picked.json"));
    restarted.note_preview("token-1", "{\"synthetic\":1}");
    restarted.note_preview("token-2", "{\"other\":1}");
    fs::write(dir.path().join("picked.json"), "{}").unwrap();
    restarted.note_applied("token-2", "ignored");
    restarted.note_applied("token-1", "picked-dataset");
    assert_eq!(restarted.lookup("picked-dataset"), Some(dir.path().join("picked.json")));
    assert_eq!(restarted.lookup("ignored"), None);
    fs::remove_file(dir.path().join(FILE)).unwrap();
    assert_eq!(restarted.lookup("synthetic"), None);
    restarted.remember("Not Valid", &dir.path().join(FILE));
    assert_eq!(restarted.lookup("Not Valid"), None);
}
