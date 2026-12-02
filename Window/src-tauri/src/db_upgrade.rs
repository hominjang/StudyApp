//! 앱 시작 시 기존 DB 1을 보존하고 검증된 DB 2 사본으로 교체한다(2026-11-27 결정: 항상 최신 저장소).
//! 원본은 이름만 바꿔 그대로 남기고, 전환 표식으로 중단 지점을 판별한다.
//! 표식이 있는 동안 `study.db`가 없어도 새 DB를 만들지 않는다.
use crate::{
    error::{AppError, AppResult},
    migration::prepare_v2_copy,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

const DB: &str = "study.db";
const PENDING: &str = "study.v2-pending.db";
const MARKER: &str = "study.migrating.json";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Marker {
    format: u32,
    backup: String,
}

fn blocked(detail: &str) -> AppError {
    AppError::new(
        "UpgradeRecoveryRequired",
        format!("저장소를 최신 형식으로 바꾸던 중 멈춘 흔적이 있어 새 저장소를 만들지 않았어요. {detail} 사용자 데이터 폴더의 study-v1-backup 파일과 {MARKER}을 확인해주세요."),
        false,
    )
}
fn io_failure() -> AppError {
    AppError::new(
        "StorageFailure",
        "저장소를 최신 형식으로 바꾸지 못했어요. 기존 기록은 그대로예요.",
        true,
    )
}
/// `study-v1-backup-YYYY-MM-DD_HHMMSS.db` 또는 `_2` 이상의 접미사.
fn valid_backup(name: &str) -> bool {
    let Some(rest) = name
        .strip_prefix("study-v1-backup-")
        .and_then(|r| r.strip_suffix(".db"))
    else {
        return false;
    };
    let (stamp, suffix) = rest.split_at(rest.len().min(17));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    stamp.len() == 17
        && digits(&stamp[0..4])
        && &stamp[4..5] == "-"
        && digits(&stamp[5..7])
        && &stamp[7..8] == "-"
        && digits(&stamp[8..10])
        && &stamp[10..11] == "_"
        && digits(&stamp[11..17])
        && (suffix.is_empty()
            || suffix
                .strip_prefix('_')
                .is_some_and(|n| digits(n) && !n.starts_with('0') && n != "1"))
}
fn backup_name(dir: &Path) -> String {
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string();
    (1u32..)
        .map(|n| {
            if n == 1 {
                format!("study-v1-backup-{stamp}.db")
            } else {
                format!("study-v1-backup-{stamp}_{n}.db")
            }
        })
        .find(|name| !dir.join(name).exists())
        .unwrap()
}

/// DB 구조 버전. 남은 SQLite 저널이 있으면 먼저 쓰기 연결로 열어 정리하게 한다.
fn version(path: &Path) -> AppResult<Option<String>> {
    if !path.exists() {
        return Ok(None);
    }
    let journal = path.with_file_name(format!("{DB}-journal"));
    if journal.exists() {
        let db = Connection::open(path)?;
        db.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))?;
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    Ok(db
        .query_row(
            "SELECT value FROM app_metadata WHERE key='db_schema_version'",
            [],
            |r| r.get(0),
        )
        .optional()?)
}
fn verified_v2(path: &Path) -> bool {
    let Ok(db) = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return false;
    };
    let ok = db
        .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
        .is_ok_and(|v| v == "ok");
    ok && db
        .query_row(
            "SELECT value FROM app_metadata WHERE key='db_schema_version'",
            [],
            |r| r.get::<_, String>(0),
        )
        .is_ok_and(|v| v == "2")
}
fn write_marker(dir: &Path, marker: &Marker) -> AppResult<()> {
    let temp = dir.join(format!("{MARKER}.tmp"));
    let _ = fs::remove_file(&temp);
    let bytes = serde_json::to_vec(marker).map_err(|_| AppError::inconsistent())?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|_| io_failure())?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| io_failure())?;
    drop(file);
    fs::rename(&temp, dir.join(MARKER)).map_err(|_| io_failure())
}
fn read_marker(dir: &Path) -> AppResult<Option<Marker>> {
    let path = dir.join(MARKER);
    if !path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(&path).map_err(|_| blocked("전환 표식을 읽지 못했어요."))?;
    let marker: Marker =
        serde_json::from_slice(&bytes).map_err(|_| blocked("전환 표식이 손상되었어요."))?;
    if marker.format != 1 || !valid_backup(&marker.backup) {
        return Err(blocked("전환 표식이 손상되었어요."));
    }
    Ok(Some(marker))
}
fn done_notice(backup: &str) -> String {
    format!("저장소를 최신 형식으로 바꿨어요. 이전 저장소는 사용자 데이터 폴더에 {backup}로 보관했어요.")
}

/// 이전 실행에서 멈춘 전환을 끝내거나 되돌린다. Ok(Some)이면 전환이 끝난 상태다.
fn resume(dir: &Path, marker: &Marker) -> AppResult<Option<String>> {
    let (db, pending, backup) = (dir.join(DB), dir.join(PENDING), dir.join(&marker.backup));
    if db.exists() {
        if verified_v2(&db) && backup.exists() {
            let _ = fs::remove_file(&pending);
            fs::remove_file(dir.join(MARKER)).map_err(|_| io_failure())?;
            return Ok(Some(done_notice(&marker.backup)));
        }
        if version(&db)?.as_deref() == Some("1") {
            // 교체 전 중단: 원본은 그대로이므로 사본만 버리고 처음부터 다시 한다.
            let _ = fs::remove_file(&pending);
            fs::remove_file(dir.join(MARKER)).map_err(|_| io_failure())?;
            return Ok(None);
        }
        return Err(blocked("현재 저장소의 상태를 판별하지 못했어요."));
    }
    if !backup.exists() {
        return Err(blocked("현재 저장소와 백업을 모두 찾지 못했어요."));
    }
    if pending.exists() && verified_v2(&pending) {
        // 원본을 백업 이름으로 옮긴 뒤 중단: 검증된 사본을 마저 옮긴다.
        fs::rename(&pending, &db).map_err(|_| io_failure())?;
        if verified_v2(&db) {
            fs::remove_file(dir.join(MARKER)).map_err(|_| io_failure())?;
            return Ok(Some(done_notice(&marker.backup)));
        }
        return Err(blocked("옮긴 저장소를 확인하지 못했어요."));
    }
    // 사본이 없으면 원본을 되살리고 처음부터 다시 한다.
    fs::rename(&backup, &db).map_err(|_| io_failure())?;
    let _ = fs::remove_file(&pending);
    fs::remove_file(dir.join(MARKER)).map_err(|_| io_failure())?;
    Ok(None)
}

/// 필요하면 전환하고 화면에 보여 줄 안내를 돌려준다. 전환이 실패해도 원본 DB 1은 그대로 남아
/// 기존 방식으로 계속 열린다. 판별할 수 없는 중단 상태만 오류로 막는다.
pub fn upgrade_to_latest(dir: &Path) -> AppResult<Option<String>> {
    if let Some(marker) = read_marker(dir)? {
        if let Some(notice) = resume(dir, &marker)? {
            return Ok(Some(notice));
        }
    }
    let db = dir.join(DB);
    if version(&db)?.as_deref() != Some("1") {
        return Ok(None);
    }
    let failed = || {
        Some("저장소를 최신 형식으로 바꾸지 못해 기존 저장소로 계속 사용해요. 기존 기록은 그대로예요. 서술형 자료는 추가할 수 없어요.".to_owned())
    };
    let pending = dir.join(PENDING);
    let _ = fs::remove_file(&pending);
    let backup = backup_name(dir);
    write_marker(dir, &Marker { format: 1, backup: backup.clone() })?;
    if prepare_v2_copy(&db, &pending).is_err() {
        let _ = fs::remove_file(&pending);
        fs::remove_file(dir.join(MARKER)).map_err(|_| io_failure())?;
        return Ok(failed());
    }
    fs::rename(&db, dir.join(&backup)).map_err(|_| io_failure())?;
    if fs::rename(&pending, &db).is_err() || !verified_v2(&db) {
        // 드문 교체 실패: 원본을 되살린다. 실패하면 표식을 남겨 다음 실행이 판별한다.
        if db.exists() {
            let _ = fs::rename(&db, &pending);
        }
        fs::rename(dir.join(&backup), &db).map_err(|_| blocked("원본을 되살리지 못했어요."))?;
        let _ = fs::remove_file(&pending);
        fs::remove_file(dir.join(MARKER)).map_err(|_| io_failure())?;
        return Ok(failed());
    }
    fs::remove_file(dir.join(MARKER)).map_err(|_| io_failure())?;
    Ok(Some(done_notice(&backup)))
}

#[cfg(test)]
mod tests;
