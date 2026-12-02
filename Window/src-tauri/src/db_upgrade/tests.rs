use super::*;
use crate::{
    migration::tests::{attempt, setup},
    runtime_store::RuntimeStore,
};

// 임시 폴더의 가상 DB만 사용한다.
fn legacy() -> (tempfile::TempDir, crate::storage::AppPaths) {
    let (temp, paths, mut store) = setup();
    attempt(&mut store, "yes", "completed");
    attempt(&mut store, "draft", "in_progress");
    drop(store);
    (temp, paths)
}
fn exams(dir: &Path) -> i64 {
    Connection::open_with_flags(dir.join(DB), OpenFlags::SQLITE_OPEN_READ_ONLY)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM exams", [], |r| r.get(0))
        .unwrap()
}
fn backups(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("study-v1-backup-"))
        .collect();
    names.sort();
    names
}
fn is_v2(paths: &crate::storage::AppPaths) -> bool {
    matches!(RuntimeStore::open(paths).unwrap(), RuntimeStore::V2(_))
}

#[test]
fn legacy_store_is_backed_up_byte_for_byte_and_replaced_by_v2() {
    let (_temp, paths) = legacy();
    let dir = &paths.db_dir;
    let original = fs::read(dir.join(DB)).unwrap();
    let before = exams(dir);
    let notice = upgrade_to_latest(dir).unwrap().unwrap();
    assert!(notice.contains("study-v1-backup-"));
    let names = backups(dir);
    assert_eq!(names.len(), 1);
    assert!(valid_backup(&names[0]));
    assert_eq!(fs::read(dir.join(&names[0])).unwrap(), original);
    assert!(verified_v2(&dir.join(DB)));
    assert_eq!(exams(dir), before);
    assert!(!dir.join(MARKER).exists() && !dir.join(PENDING).exists());
    assert!(is_v2(&paths));
    // 이미 최신이면 아무것도 하지 않는다.
    assert_eq!(upgrade_to_latest(dir).unwrap(), None);
    assert_eq!(backups(dir).len(), 1);
}

#[test]
fn missing_or_current_store_is_left_alone() {
    let temp = tempfile::tempdir().unwrap();
    assert_eq!(upgrade_to_latest(temp.path()).unwrap(), None);
    assert!(fs::read_dir(temp.path()).unwrap().next().is_none());
}

#[test]
fn failed_copy_keeps_the_original_untouched_and_usable() {
    let (_temp, paths) = legacy();
    let dir = &paths.db_dir;
    Connection::open(dir.join(DB))
        .unwrap()
        .execute("UPDATE app_metadata SET value='broken' WHERE key='application_id'", [])
        .unwrap();
    let original = fs::read(dir.join(DB)).unwrap();
    let notice = upgrade_to_latest(dir).unwrap().unwrap();
    assert!(notice.contains("기존 저장소로 계속"));
    assert_eq!(fs::read(dir.join(DB)).unwrap(), original);
    assert!(backups(dir).is_empty());
    assert!(!dir.join(MARKER).exists() && !dir.join(PENDING).exists());
}

#[test]
fn interrupted_after_moving_the_original_finishes_on_next_start() {
    let (_temp, paths) = legacy();
    let dir = &paths.db_dir;
    let original = fs::read(dir.join(DB)).unwrap();
    let backup = "study-v1-backup-2026-11-27_101500.db";
    write_marker(dir, &Marker { format: 1, backup: backup.into() }).unwrap();
    prepare_v2_copy(&dir.join(DB), &dir.join(PENDING)).unwrap();
    fs::rename(dir.join(DB), dir.join(backup)).unwrap();
    // study.db가 없어도 새 DB를 만들지 않고 사본을 마저 옮긴다.
    let notice = upgrade_to_latest(dir).unwrap().unwrap();
    assert!(notice.contains(backup));
    assert!(verified_v2(&dir.join(DB)));
    assert_eq!(fs::read(dir.join(backup)).unwrap(), original);
    assert!(!dir.join(MARKER).exists());
}

#[test]
fn interrupted_before_the_swap_restarts_from_the_original() {
    let (_temp, paths) = legacy();
    let dir = &paths.db_dir;
    write_marker(dir, &Marker { format: 1, backup: "study-v1-backup-2026-11-27_101500.db".into() }).unwrap();
    fs::write(dir.join(PENDING), b"partial copy").unwrap();
    assert!(upgrade_to_latest(dir).unwrap().is_some());
    assert!(verified_v2(&dir.join(DB)));
    assert_eq!(backups(dir).len(), 1);
    assert!(!dir.join(PENDING).exists() && !dir.join(MARKER).exists());
}

#[test]
fn missing_copy_restores_the_backup_then_upgrades() {
    let (_temp, paths) = legacy();
    let dir = &paths.db_dir;
    let backup = "study-v1-backup-2026-11-27_101500.db";
    write_marker(dir, &Marker { format: 1, backup: backup.into() }).unwrap();
    fs::rename(dir.join(DB), dir.join(backup)).unwrap();
    assert!(upgrade_to_latest(dir).unwrap().is_some());
    assert!(verified_v2(&dir.join(DB)));
    assert_eq!(backups(dir).len(), 1, "되살린 원본을 다시 백업한다");
}

#[test]
fn unknown_interrupted_state_never_creates_a_new_store() {
    let (_temp, paths) = legacy();
    let dir = &paths.db_dir;
    write_marker(dir, &Marker { format: 1, backup: "study-v1-backup-2026-11-27_101500.db".into() }).unwrap();
    fs::remove_file(dir.join(DB)).unwrap();
    assert_eq!(upgrade_to_latest(dir).unwrap_err().code, "UpgradeRecoveryRequired");
    assert!(!dir.join(DB).exists());
    fs::write(dir.join(MARKER), b"{not json").unwrap();
    assert_eq!(upgrade_to_latest(dir).unwrap_err().code, "UpgradeRecoveryRequired");
    fs::write(dir.join(MARKER), br#"{"format":1,"backup":"../escape.db"}"#).unwrap();
    assert_eq!(upgrade_to_latest(dir).unwrap_err().code, "UpgradeRecoveryRequired");
    assert!(!dir.join(DB).exists());
}

#[test]
fn backup_names_are_validated_and_never_reused() {
    for good in ["study-v1-backup-2026-11-27_101500.db", "study-v1-backup-2026-11-27_101500_2.db"] {
        assert!(valid_backup(good), "{good}");
    }
    for bad in ["study.db", "study-v1-backup-2026-11-27_1015.db", "study-v1-backup-2026-11-27_101500_1.db", "../study-v1-backup-2026-11-27_101500.db"] {
        assert!(!valid_backup(bad), "{bad}");
    }
    let temp = tempfile::tempdir().unwrap();
    let first = backup_name(temp.path());
    fs::write(temp.path().join(&first), b"x").unwrap();
    let second = backup_name(temp.path());
    assert_ne!(first, second);
    assert!(valid_backup(&second));
}
