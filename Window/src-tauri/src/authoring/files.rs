//! 사용자가 대화상자로 고른 학습 JSON 파일과 같은 폴더의 짝 보충 파일만 읽고 쓴다.
//! `<이름>.json` ↔ `<이름>.supplement.json`, 기존 구성 `learning.json` ↔ `supplement.json`.
//! 파일 하나의 교체만 OS에 맡기고, 두 파일의 중간 상태는 저장 기록으로 식별해 복구한다.
#[cfg(test)]
use super::sources::SourceBook;
use super::{build, read_package, validate, Draft, Output};
use crate::{
    error::{AppError, AppResult},
    learning_format::MAX_JSON_BYTES,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

const VERSION_DIR: &str = "version";

/// 학습 파일과 짝 보충 파일의 이름. 대화상자가 돌려준 파일 이름에서만 만든다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Names {
    learning: String,
    supplement: String,
}
impl Names {
    pub(crate) fn of(file_name: &str) -> AppResult<Self> {
        let lower = file_name.to_lowercase();
        let invalid = || {
            AppError::new(
                "ValidationError",
                "학습 자료 JSON 파일(.json)을 골라주세요. 보충 파일(.supplement.json)은 학습 파일과 함께 자동으로 처리해요.",
                false,
            )
        };
        if !lower.ends_with(".json")
            || lower.ends_with(".supplement.json")
            || file_name.contains(['/', '\\', ':'])
            || file_name.starts_with('.')
            || file_name.len() <= 5
        {
            return Err(invalid());
        }
        let stem = &file_name[..file_name.len() - 5];
        let supplement = if lower == "learning.json" {
            "supplement.json".to_owned()
        } else {
            format!("{stem}.supplement.json")
        };
        Ok(Self {
            learning: file_name.to_owned(),
            supplement,
        })
    }
    fn list(&self) -> [&str; 2] {
        [&self.learning, &self.supplement]
    }
    fn journal(&self) -> String {
        format!(".{}.save-pending.json", stem(&self.learning))
    }
}

struct FolderSession {
    folder: PathBuf,
    names: Names,
    /// 열기·저장 성공 시점의 파일 해시. None은 파일 없음.
    hashes: [Option<String>; 2],
}
#[derive(Default)]
pub struct EditorFiles {
    sessions: HashMap<String, FolderSession>,
    #[cfg(test)]
    pub(crate) sources: SourceBook,
}

#[derive(Serialize)]
pub struct Opened {
    pub session_id: String,
    pub file_name: String,
    pub draft: Draft,
    pub recovered: Option<&'static str>,
}
#[cfg(test)]
#[derive(Serialize)]
pub struct Attached {
    pub session_id: String,
    pub file_name: String,
    pub existing_dataset_id: Option<String>,
    pub has_learning: bool,
    pub recovered: Option<&'static str>,
}
#[derive(Debug, Serialize)]
pub struct SaveOutcome {
    pub status: &'static str,
    pub version: &'static str,
    pub learning_json: String,
    pub supplement_json: Option<String>,
    pub backups: Vec<String>,
    pub warnings: Vec<&'static str>,
    pub journal_left: bool,
    pub recovered: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JournalTarget {
    name: String,
    previous_hash: Option<String>,
    new_hash: String,
    backup: Option<String>,
    temp: String,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JournalBody {
    format: u32,
    targets: Vec<JournalTarget>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    body: JournalBody,
    checksum: String,
}

/// 테스트에서 실패·강제 종료 지점을 흉내 낸다. 실제 저장은 항상 `no_fault`를 쓴다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    BeforeBackup,
    BeforeJournal,
    AfterFirstReplace,
    BeforeJournalRemove,
}
pub(crate) fn no_fault(_: Step) -> AppResult<()> {
    Ok(())
}
pub(crate) const CRASH: &str = "TestCrash";

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn io_failure() -> AppError {
    AppError::new(
        "FileWriteFailure",
        "자료 파일을 저장하지 못했어요. 폴더 권한과 남은 공간을 확인한 뒤 다시 시도해주세요. 기존 파일은 유지했어요.",
        true,
    )
}
fn read_failure() -> AppError {
    AppError::new(
        "FileReadFailure",
        "자료 폴더의 파일을 읽지 못했어요. 파일과 접근 권한을 확인해주세요.",
        true,
    )
}
fn recovery_required(detail: String) -> AppError {
    AppError::new(
        "RecoveryRequired",
        format!("이전 저장이 중간에 멈춘 흔적이 있어 파일을 자동으로 바꾸지 않았어요. {detail} 백업을 확인해 직접 복구한 뒤 version 폴더의 .save-pending.json 기록 파일을 지우면 다시 저장할 수 있어요."),
        false,
    )
}

fn read_bytes(path: &Path) -> AppResult<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(read_failure()),
    };
    if !file.metadata().map_err(|_| read_failure())?.is_file() {
        return Err(read_failure());
    }
    let mut bytes = Vec::new();
    file.take((MAX_JSON_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| read_failure())?;
    if bytes.len() > MAX_JSON_BYTES {
        return Err(AppError::new(
            "ValidationError",
            "자료 파일은 각각 16 MiB 이하로 준비해주세요.",
            false,
        ));
    }
    Ok(Some(bytes))
}
fn text(bytes: &[u8]) -> AppResult<String> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        AppError::new(
            "ValidationError",
            "UTF-8로 저장한 JSON 파일이어야 해요.",
            false,
        )
    })?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text).to_owned())
}
fn current_hash(path: &Path) -> AppResult<Option<String>> {
    Ok(read_bytes(path)?.map(|b| hash(&b)))
}
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
/// 저장 대화상자의 기본 파일 이름. 파일 이름에 쓸 수 없는 문자는 `_`로 바꾼다.
#[cfg(test)]
pub fn suggested_name(title: &str) -> String {
    let cleaned: String = title
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .take(80)
        .collect();
    let cleaned = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if cleaned.is_empty() || cleaned.to_lowercase().ends_with(".supplement") {
        "내 학습 자료.json".into()
    } else {
        format!("{cleaned}.json")
    }
}

/// 대화상자가 돌려준 파일 경로를 폴더와 이름으로 나눈다.
fn split(file: &Path) -> AppResult<(PathBuf, Names)> {
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(read_failure)?;
    let folder = file.parent().ok_or_else(read_failure)?.to_path_buf();
    Ok((folder, Names::of(&name)?))
}

fn temp_name(target: &str) -> String {
    format!(".{target}.{}.tmp", Uuid::new_v4())
}
fn valid_temp(target: &str, name: &str) -> bool {
    name.strip_prefix(&format!(".{target}."))
        .and_then(|rest| rest.strip_suffix(".tmp"))
        .is_some_and(|id| Uuid::parse_str(id).is_ok_and(|u| u.to_string() == id))
}
fn stem(target: &str) -> &str {
    target.trim_end_matches(".json")
}
/// `learning_YYYY-MM-DD_HHMMSS.json` 또는 같은 이름에 `_2` 이상의 접미사.
fn valid_backup(target: &str, name: &str) -> bool {
    let Some(rest) = name
        .strip_prefix(&format!("{}_", stem(target)))
        .and_then(|r| r.strip_suffix(".json"))
    else {
        return false;
    };
    if !rest.is_ascii() {
        return false;
    }
    let (stamp, suffix) = rest.split_at(rest.len().min(17));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let shape = stamp.len() == 17
        && digits(&stamp[0..4])
        && &stamp[4..5] == "-"
        && digits(&stamp[5..7])
        && &stamp[7..8] == "-"
        && digits(&stamp[8..10])
        && &stamp[10..11] == "_"
        && digits(&stamp[11..17]);
    shape
        && (suffix.is_empty()
            || suffix
                .strip_prefix('_')
                .is_some_and(|n| digits(n) && !n.starts_with('0') && n != "1"))
}

fn journal_path(folder: &Path, names: &Names) -> PathBuf {
    folder.join(VERSION_DIR).join(names.journal())
}
fn checksum(body: &JournalBody) -> AppResult<String> {
    Ok(hash(
        serde_json::to_string(body)
            .map_err(|_| AppError::inconsistent())?
            .as_bytes(),
    ))
}
fn load_journal(folder: &Path, names: &Names) -> AppResult<Option<JournalBody>> {
    let Some(bytes) = read_bytes(&journal_path(folder, names))
        .map_err(|_| recovery_required("저장 기록을 읽지 못했어요.".into()))?
    else {
        return Ok(None);
    };
    let corrupt = || recovery_required("저장 기록이 손상되었어요.".into());
    let journal: Journal = serde_json::from_slice(&bytes).map_err(|_| corrupt())?;
    if journal.body.format != 1 || checksum(&journal.body)? != journal.checksum {
        return Err(corrupt());
    }
    let mut seen = Vec::new();
    for target in &journal.body.targets {
        // 기록의 이름은 신뢰하지 않고 허용된 대상·백업·임시 이름 형식만 받는다.
        if !names.list().contains(&target.name.as_str())
            || seen.contains(&target.name)
            || !valid_temp(&target.name, &target.temp)
            || target
                .backup
                .as_ref()
                .is_some_and(|b| !valid_backup(&target.name, b))
            || target.backup.is_some() != target.previous_hash.is_some()
        {
            return Err(corrupt());
        }
        seen.push(target.name.clone());
    }
    Ok(Some(journal.body))
}
/// 임시 이름으로 쓰고 디스크에 반영한 뒤 기록 이름을 만든다. 기존 기록이 있으면 실패한다.
fn write_journal(folder: &Path, names: &Names, body: JournalBody) -> AppResult<()> {
    let path = journal_path(folder, names);
    let journal = Journal {
        checksum: checksum(&body)?,
        body,
    };
    let bytes = serde_json::to_vec_pretty(&journal).map_err(|_| AppError::inconsistent())?;
    let temp = folder
        .join(VERSION_DIR)
        .join(format!("{}.{}.tmp", names.journal(), Uuid::new_v4()));
    write_new(&temp, &bytes).map_err(|_| io_failure())?;
    if path.exists() {
        let _ = fs::remove_file(&temp);
        return Err(recovery_required("저장 기록이 이미 있어요.".into()));
    }
    fs::rename(&temp, &path).map_err(|_| {
        let _ = fs::remove_file(&temp);
        io_failure()
    })
}

#[derive(Debug, PartialEq, Eq)]
enum State {
    Previous,
    New,
    Unknown,
}
fn state_label(state: &State) -> &'static str {
    match state {
        State::Previous => "이전 내용",
        State::New => "새 내용",
        State::Unknown => "알 수 없는 내용",
    }
}

/// 남은 저장 기록을 처리한다. 반복 실행해도 같은 판정을 하며 기록은 마지막에만 지운다.
pub(crate) fn recover(folder: &Path, names: &Names) -> AppResult<Option<&'static str>> {
    let Some(body) = load_journal(folder, names)? else {
        return Ok(None);
    };
    let mut states = Vec::new();
    for target in &body.targets {
        let now = current_hash(&folder.join(&target.name))
            .map_err(|_| recovery_required(format!("{}을 읽지 못했어요.", target.name)))?;
        let state = if now.as_deref() == Some(target.new_hash.as_str()) {
            State::New
        } else if now == target.previous_hash {
            State::Previous
        } else {
            State::Unknown
        };
        states.push(state);
    }
    let summary = || {
        body.targets
            .iter()
            .zip(&states)
            .map(|(t, s)| {
                let backup = t
                    .backup
                    .as_ref()
                    .map(|b| format!(", 백업 {VERSION_DIR}/{b}"))
                    .unwrap_or_default();
                format!("{}: {}{backup}", t.name, state_label(s))
            })
            .collect::<Vec<_>>()
            .join(" · ")
    };
    if states.contains(&State::Unknown) {
        return Err(recovery_required(format!("{}.", summary())));
    }
    let outcome = if states.iter().all(|s| *s == State::New) {
        "completed"
    } else if states.iter().all(|s| *s == State::Previous) {
        "not_applied"
    } else {
        // 되돌리기 전에 필요한 백업을 모두 확인한다. 하나라도 이상하면 아무것도 바꾸지 않는다.
        for (target, state) in body.targets.iter().zip(&states) {
            if *state == State::New {
                if let (Some(backup), Some(expected)) = (&target.backup, &target.previous_hash) {
                    let actual = current_hash(&folder.join(VERSION_DIR).join(backup))
                        .ok()
                        .flatten();
                    if actual.as_deref() != Some(expected.as_str()) {
                        return Err(recovery_required(format!(
                            "{}. 필요한 백업이 없거나 손상되었어요.",
                            summary()
                        )));
                    }
                }
            }
        }
        for (target, state) in body.targets.iter().zip(&states) {
            if *state != State::New {
                continue;
            }
            let path = folder.join(&target.name);
            match &target.backup {
                Some(backup) => {
                    let bytes = read_bytes(&folder.join(VERSION_DIR).join(backup))
                        .ok()
                        .flatten()
                        .ok_or_else(|| recovery_required(format!("{}.", summary())))?;
                    let temp = folder.join(temp_name(&target.name));
                    write_new(&temp, &bytes)
                        .and_then(|_| fs::rename(&temp, &path))
                        .map_err(|_| {
                            let _ = fs::remove_file(&temp);
                            recovery_required(format!(
                                "{}. 이전 내용으로 되돌리지 못했어요.",
                                summary()
                            ))
                        })?;
                }
                None => fs::remove_file(&path).map_err(|_| {
                    recovery_required(format!("{}. 새로 만든 파일을 지우지 못했어요.", summary()))
                })?,
            }
        }
        "rolled_back"
    };
    for target in &body.targets {
        let _ = fs::remove_file(folder.join(&target.temp));
    }
    fs::remove_file(journal_path(folder, names))
        .map_err(|_| recovery_required("저장 기록을 정리하지 못했어요.".into()))?;
    Ok(Some(outcome))
}

fn read_targets(folder: &Path, names: &Names) -> AppResult<[Option<Vec<u8>>; 2]> {
    Ok([
        read_bytes(&folder.join(&names.learning))?,
        read_bytes(&folder.join(&names.supplement))?,
    ])
}
fn dataset_id_of(bytes: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(&text(bytes).ok()?).ok()?;
    value.get("dataset_id")?.as_str().map(str::to_owned)
}
fn normalized(files: &[Option<Vec<u8>>; 2]) -> Option<Output> {
    let learning = text(files[0].as_ref()?).ok()?;
    let supplement = files[1].as_ref().map(|b| text(b)).transpose().ok()?;
    build(&read_package(&learning, supplement.as_deref()).ok()?).ok()
}
#[cfg(test)]
fn catalog_warning(folder: &Path, version: &str) -> Option<&'static str> {
    if version != "2.0" {
        return None;
    }
    let bytes = read_bytes(&folder.parent()?.join("catalog.json")).ok()??;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    (value.get("schema_version")?.as_str()? == "1.0").then_some("catalog_version")
}
fn pick_backup_suffix(folder: &Path, names: &Names, stamp: &str) -> String {
    let dir = folder.join(VERSION_DIR);
    for n in 1u32.. {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!("_{n}")
        };
        if names.list().iter().all(|t| {
            !dir.join(format!("{}_{stamp}{suffix}.json", stem(t)))
                .exists()
        }) {
            return suffix;
        }
    }
    unreachable!()
}

impl EditorFiles {
    #[cfg(test)]
    pub fn new(sources: PathBuf) -> Self {
        Self {
            sessions: HashMap::new(),
            sources: SourceBook::at(sources),
        }
    }
    fn insert(&mut self, folder: PathBuf, names: Names, hashes: [Option<String>; 2]) -> String {
        let id = Uuid::new_v4().to_string();
        self.sessions.insert(
            id.clone(),
            FolderSession {
                folder,
                names,
                hashes,
            },
        );
        id
    }
    fn session(&self, session_id: &str) -> AppResult<&FolderSession> {
        self.sessions.get(session_id).ok_or_else(|| {
            AppError::new(
                "SessionExpired",
                "저장할 파일 정보를 찾지 못했어요. 파일을 다시 선택해주세요.",
                false,
            )
        })
    }

    /// 열기 전에 남은 저장 기록을 처리하고, 내용 오류가 있어도 초안으로 연다.
    pub fn open(&mut self, file: PathBuf) -> AppResult<Opened> {
        let (folder, names) = split(&file)?;
        let recovered = recover(&folder, &names)?;
        let files = read_targets(&folder, &names)?;
        let Some(learning) = &files[0] else {
            return Err(AppError::new(
                "NotFound",
                "선택한 학습 자료 파일을 찾지 못했어요. 다시 선택해주세요.",
                false,
            ));
        };
        let supplement = files[1].as_ref().map(|b| text(b)).transpose()?;
        #[allow(unused_mut)]
        let mut draft = read_package(&text(learning)?, supplement.as_deref())?;
        #[cfg(test)]
        super::repair_ids(&mut draft);
        let hashes = [files[0].as_deref().map(hash), files[1].as_deref().map(hash)];
        #[cfg(test)]
        self.sources.remember(&draft.dataset_id, &file);
        Ok(Opened {
            file_name: names.learning.clone(),
            session_id: self.insert(folder, names, hashes),
            draft,
            recovered,
        })
    }

    /// 저장할 파일을 등록한다. 이미 있으면 덮어쓰기 확인은 화면이 자료 ID를 보고 받는다.
    #[cfg(test)]
    pub fn attach(&mut self, file: PathBuf) -> AppResult<Attached> {
        let (folder, names) = split(&file)?;
        let recovered = recover(&folder, &names)?;
        let files = read_targets(&folder, &names)?;
        let hashes = [files[0].as_deref().map(hash), files[1].as_deref().map(hash)];
        Ok(Attached {
            file_name: names.learning.clone(),
            existing_dataset_id: files[0].as_deref().and_then(dataset_id_of),
            has_learning: files[0].is_some(),
            session_id: self.insert(folder, names, hashes),
            recovered,
        })
    }

    pub fn save(&mut self, session_id: &str, draft: &Draft) -> AppResult<SaveOutcome> {
        self.save_with(session_id, draft, &mut no_fault)
    }

    pub(crate) fn save_with(
        &mut self,
        session_id: &str,
        draft: &Draft,
        fault: &mut dyn FnMut(Step) -> AppResult<()>,
    ) -> AppResult<SaveOutcome> {
        let report = validate(draft);
        if let Some(first) = report.errors.first() {
            return Err(AppError {
                code: "ValidationError",
                message: "저장하기 전에 표시된 오류를 고쳐주세요.".into(),
                field_path: Some(first.path.clone()),
                retryable: false,
            });
        }
        let session = self.session(session_id)?;
        let (folder, names) = (session.folder.clone(), session.names.clone());
        let expected = session.hashes.clone();
        let recovered = recover(&folder, &names)?;
        let files = read_targets(&folder, &names)?;
        let hashes = [files[0].as_deref().map(hash), files[1].as_deref().map(hash)];
        if hashes != expected {
            return Err(AppError::new(
                "FileConflict",
                "편집을 시작한 뒤 다른 곳에서 자료 파일이 바뀌었어요. 덮어쓰지 않았어요. 다시 열거나 다른 이름으로 저장해주세요.",
                false,
            ));
        }
        if let Some(bytes) = &files[0] {
            if dataset_id_of(bytes).as_deref() != Some(draft.dataset_id.as_str()) {
                return Err(AppError::new(
                    "DatasetMismatch",
                    "선택한 파일에는 다른 자료가 있어요. 덮어쓰지 않았어요. 다른 이름으로 저장해주세요.",
                    false,
                ));
            }
        }
        let output = build(draft)?;
        #[cfg(test)]
        let warnings: Vec<&'static str> = catalog_warning(&folder, output.version)
            .into_iter()
            .collect();
        #[cfg(not(test))]
        let warnings: Vec<&'static str> = Vec::new();
        let unchanged = |recovered| SaveOutcome {
            status: "unchanged",
            version: output.version,
            learning_json: output.learning.clone(),
            supplement_json: output.supplement.clone(),
            backups: Vec::new(),
            warnings: warnings.clone(),
            journal_left: false,
            recovered,
        };
        #[cfg(test)]
        let learning_path = folder.join(&names.learning);
        if files[0].is_some() && normalized(&files).as_ref() == Some(&output) {
            #[cfg(test)]
            self.sources.remember(&draft.dataset_id, &learning_path);
            return Ok(unchanged(recovered));
        }
        let targets_list = names.list();
        // 보충 출력이 없으면 기존 보충 파일은 그대로 둔다(생략은 가져오기에서 "유지").
        let mut plan: Vec<(usize, &[u8])> = vec![(0, output.learning.as_bytes())];
        if let Some(supplement) = &output.supplement {
            plan.push((1, supplement.as_bytes()));
        }
        let mut temps: Vec<PathBuf> = Vec::new();
        let cleanup = |temps: &[PathBuf]| {
            for temp in temps {
                let _ = fs::remove_file(temp);
            }
        };
        let mut targets = Vec::new();
        for (index, bytes) in &plan {
            let name = temp_name(targets_list[*index]);
            let path = folder.join(&name);
            if write_new(&path, bytes).is_err() {
                cleanup(&temps);
                return Err(io_failure());
            }
            temps.push(path);
            targets.push(JournalTarget {
                name: targets_list[*index].into(),
                previous_hash: hashes[*index].clone(),
                new_hash: hash(bytes),
                backup: None,
                temp: name,
            });
        }
        if let Err(error) = fault(Step::BeforeBackup) {
            cleanup(&temps);
            return Err(error);
        }
        let stamp = chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string();
        let mut backups = Vec::new();
        if fs::create_dir_all(folder.join(VERSION_DIR)).is_err() {
            cleanup(&temps);
            return Err(io_failure());
        }
        if targets.iter().any(|t| t.previous_hash.is_some()) {
            let suffix = pick_backup_suffix(&folder, &names, &stamp);
            for target in &mut targets {
                let index = targets_list.iter().position(|t| *t == target.name).unwrap();
                let Some(previous) = &files[index] else {
                    continue;
                };
                let name = format!("{}_{stamp}{suffix}.json", stem(&target.name));
                let path = folder.join(VERSION_DIR).join(&name);
                // 해시를 확인한 바이트를 그대로 새 파일로 쓴다. 기존 백업은 덮어쓰지 않는다.
                let verified = write_new(&path, previous).is_ok()
                    && current_hash(&path).ok().flatten() == target.previous_hash;
                if !verified {
                    cleanup(&temps);
                    return Err(AppError::new(
                        "BackupFailure",
                        "백업을 만들지 못해 저장하지 않았어요. 기존 파일은 그대로예요.",
                        true,
                    ));
                }
                target.backup = Some(name.clone());
                backups.push(format!("{VERSION_DIR}/{name}"));
            }
        }
        if let Err(error) = fault(Step::BeforeJournal) {
            cleanup(&temps);
            return Err(error);
        }
        if let Err(error) = write_journal(
            &folder,
            &names,
            JournalBody {
                format: 1,
                targets: targets.clone(),
            },
        ) {
            cleanup(&temps);
            return Err(error);
        }
        let mut new_hashes = hashes.clone();
        for (position, target) in targets.iter().enumerate() {
            let step = if position == 1 {
                fault(Step::AfterFirstReplace)
            } else {
                Ok(())
            };
            let replaced = step.and_then(|_| {
                fs::rename(folder.join(&target.temp), folder.join(&target.name))
                    .map_err(|_| io_failure())
            });
            if let Err(error) = replaced {
                if error.code == CRASH {
                    return Err(error);
                }
                return Err(match recover(&folder, &names) {
                    Ok(_) => AppError::new(
                        "FileWriteFailure",
                        "자료 파일을 모두 저장하지 못해 이전 내용으로 되돌렸어요. 다시 시도해주세요.",
                        true,
                    ),
                    Err(recovery) => recovery,
                });
            }
            let index = targets_list.iter().position(|t| *t == target.name).unwrap();
            new_hashes[index] = Some(target.new_hash.clone());
        }
        let journal_left = fault(Step::BeforeJournalRemove)
            .and_then(|_| fs::remove_file(journal_path(&folder, &names)).map_err(|_| io_failure()))
            .is_err();
        if let Some(session) = self.sessions.get_mut(session_id) {
            session.hashes = new_hashes;
        }
        #[cfg(test)]
        self.sources.remember(&draft.dataset_id, &learning_path);
        let mut outcome = unchanged(recovered);
        outcome.status = "saved";
        outcome.backups = backups;
        outcome.journal_left = journal_left;
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests;
