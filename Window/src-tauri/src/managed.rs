//! Current materials live exclusively in managed JSON folders. No material SQL mirror.
use crate::{
    authoring::{
        self,
        files::{EditorFiles, Opened, SaveOutcome},
        Draft,
    },
    error::{AppError, AppResult},
    transfer::{ImportPreview, ImportRequest, ImportResult},
    validation::is_valid_id,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;
mod delete;
pub use delete::{DeletePreview, DeleteRequest, DeleteResult};

fn unavailable() -> AppError {
    AppError::new(
        "DataUnavailable",
        "관리 자료 파일을 확인하지 못했어요. data 폴더의 파일과 쓰기 권한을 확인해주세요.",
        false,
    )
}
fn conflict() -> AppError {
    AppError::new(
        "ImportConflict",
        "자료가 바뀌었어요. 다시 열거나 미리보기를 만들어주세요.",
        false,
    )
}
fn safe_dir(root: &Path, id: &str) -> AppResult<PathBuf> {
    if !is_valid_id(id) {
        return Err(AppError::validation("dataset_id"));
    }
    fs::create_dir_all(root).map_err(|_| unavailable())?;
    let root = root.canonicalize().map_err(|_| unavailable())?;
    let folder = root.join(id);
    if folder.exists()
        && (fs::symlink_metadata(&folder)?.file_type().is_symlink()
            || folder.canonicalize()?.parent() != Some(root.as_path()))
    {
        return Err(unavailable());
    }
    Ok(folder)
}
fn check_files(folder: &Path) -> AppResult<()> {
    for name in ["learning.json", "supplement.json", "version"] {
        let path = folder.join(name);
        if path.exists() && fs::symlink_metadata(path)?.file_type().is_symlink() {
            return Err(unavailable());
        }
    }
    if folder.join("version").is_dir() {
        for entry in fs::read_dir(folder.join("version"))? {
            if entry?.file_type()?.is_symlink() {
                return Err(unavailable());
            }
        }
    }
    Ok(())
}
fn bounded_read(path: &Path) -> AppResult<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take((crate::learning_format::MAX_JSON_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > crate::learning_format::MAX_JSON_BYTES {
        return Err(unavailable());
    }
    Ok(bytes)
}

/// Read-only deployment validation. Never opens a DB, repairs files, or returns material text.
pub(crate) fn validate_directory(root: &Path) -> AppResult<(usize, usize)> {
    if !root.is_dir() {
        return Err(unavailable());
    }
    let mut datasets = 0;
    let mut items = 0;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let id = entry.file_name().into_string().map_err(|_| unavailable())?;
        if !entry.file_type()?.is_dir() || !is_valid_id(&id) {
            return Err(unavailable());
        }
        let folder = entry.path();
        check_files(&folder)?;
        if folder.join("version/.learning.save-pending.json").exists() {
            return Err(unavailable());
        }
        let learning = String::from_utf8(bounded_read(&folder.join("learning.json"))?)
            .map_err(|_| unavailable())?;
        let supplement = if folder.join("supplement.json").exists() {
            Some(
                String::from_utf8(bounded_read(&folder.join("supplement.json"))?)
                    .map_err(|_| unavailable())?,
            )
        } else {
            None
        };
        let draft = strict(&learning, supplement.as_deref())?;
        if draft.dataset_id != id {
            return Err(unavailable());
        }
        datasets += 1;
        items += draft.items.len();
    }
    Ok((datasets, items))
}
pub fn strict(learning: &str, supplement: Option<&str>) -> AppResult<Draft> {
    read_managed(learning, supplement, false)
}

fn read_managed(
    learning: &str,
    supplement: Option<&str>,
    allow_invalid_category: bool,
) -> AppResult<Draft> {
    let package = crate::learning_format::parse_package_with_categories(
        learning.as_bytes(),
        supplement.map(str::as_bytes),
        allow_invalid_category,
    )?;
    if package.learning.schema_version != "2.0" {
        return Err(AppError::new(
            "UnsupportedFormat",
            "새 앱에서는 2.0 형식의 자료를 사용해주세요.",
            false,
        ));
    }
    let draft = authoring::read_package(learning, supplement)?;
    if authoring::validate(&draft).errors.iter().any(|issue| {
        !(allow_invalid_category
            && issue.code == "invalid_type"
            && issue.path.ends_with(".supplement.category"))
    }) {
        return Err(AppError::validation("learning"));
    }
    Ok(draft)
}
pub fn fingerprint(root: &Path, id: &str) -> AppResult<Option<String>> {
    let folder = safe_dir(root, id)?;
    if !folder.exists() {
        return Ok(None);
    }
    check_files(&folder)?;
    let mut h = Sha256::new();
    for name in ["learning.json", "supplement.json"] {
        let path = folder.join(name);
        if path.exists() {
            let bytes = bounded_read(&path)?;
            h.update([1]);
            h.update((bytes.len() as u64).to_le_bytes());
            h.update(bytes);
        } else {
            h.update([0]);
        }
    }
    Ok(Some(format!("{:x}", h.finalize())))
}
pub fn load_one(root: &Path, id: &str) -> AppResult<Draft> {
    let folder = safe_dir(root, id)?;
    check_files(&folder)?;
    let opened = EditorFiles::default().open(folder.join("learning.json"))?;
    // Validate original bytes too: legacy/invalid input must never be silently repaired.
    let learning = String::from_utf8(bounded_read(&folder.join("learning.json"))?)
        .map_err(|_| unavailable())?;
    let supplement = if folder.join("supplement.json").exists() {
        Some(
            String::from_utf8(bounded_read(&folder.join("supplement.json"))?)
                .map_err(|_| unavailable())?,
        )
    } else {
        None
    };
    let draft = read_managed(&learning, supplement.as_deref(), true)?;
    let _ = opened;
    if draft.dataset_id != id {
        return Err(unavailable());
    }
    Ok(draft)
}
pub fn scan(root: &Path) -> AppResult<(Vec<Draft>, usize)> {
    fs::create_dir_all(root).map_err(|_| unavailable())?;
    let mut ids = Vec::new();
    for entry in fs::read_dir(root).map_err(|_| unavailable())? {
        let entry = entry.map_err(|_| unavailable())?;
        if entry.file_type()?.is_dir() || entry.file_type()?.is_symlink() {
            if let Some(id) = entry.file_name().to_str().filter(|s| is_valid_id(s)) {
                if id == "version" && !entry.path().join("learning.json").exists() {
                    continue;
                }
                ids.push(id.to_owned());
            }
        }
    }
    ids.sort();
    let mut result = Vec::new();
    let mut invalid = 0;
    for id in ids {
        match load_one(root, &id) {
            Ok(d) => result.push(d),
            Err(_) => invalid += 1,
        }
    }
    Ok((result, invalid))
}
pub fn browse(
    root: &Path,
    r: crate::study_material::StudyRequest,
) -> AppResult<crate::study_material::StudyPage> {
    use crate::exam::{valid_category_name, ExamCategory};
    use crate::study_material::{StudyItem, StudyPage};
    if !(1..=50).contains(&r.limit)
        || r.offset % r.limit != 0
        || r.search.len() > 512
        || r.dataset_id.as_ref().is_some_and(|id| !is_valid_id(id))
        || r.item_id
            .as_ref()
            .is_some_and(|id| r.dataset_id.is_none() || !is_valid_id(id))
        || (r.category.is_some() && r.dataset_id.is_none())
        || matches!(&r.category, Some(ExamCategory::Named(name)) if !valid_category_name(name))
    {
        return Err(AppError::validation("study_scope"));
    }
    let materials = if let Some(id) = &r.dataset_id {
        vec![load_one(root, id)?]
    } else {
        scan(root)?.0
    };
    let mut items = Vec::new();
    let search = r.search.to_lowercase();
    for d in materials {
        let hash = fingerprint(root, &d.dataset_id)?.ok_or_else(unavailable)?;
        // The displayed values and edit precondition must come from the same file state.
        let fresh = load_one(root, &d.dataset_id)?;
        if authoring::build(&fresh)? != authoring::build(&d)?
            || fingerprint(root, &d.dataset_id)?.as_ref() != Some(&hash)
        {
            return Err(conflict());
        }
        for i in d.items {
            if r.item_id.as_ref().is_none_or(|id| &i.id == id)
                && r.category.as_ref().is_none_or(|category| {
                    &ExamCategory::from_value(i.supplement.get("category")) == category
                })
                && i.question.to_lowercase().contains(&search)
            {
                items.push(StudyItem {
                    material_hash: hash.clone(),
                    dataset_revision: 1,
                    dataset_id: d.dataset_id.clone(),
                    item_id: i.id,
                    dataset_title: d.title.clone(),
                    question: i.question,
                    criteria: i.criteria,
                    explanation: i
                        .supplement
                        .get("explanation")
                        .and_then(|x| x.as_str())
                        .map(str::to_owned),
                });
            }
        }
    }
    let total = items.len() as u32;
    let offset = r.offset.min(total.saturating_sub(1) / r.limit * r.limit);
    Ok(StudyPage {
        total,
        offset,
        limit: r.limit,
        items: items
            .into_iter()
            .skip(offset as usize)
            .take(r.limit as usize)
            .collect(),
    })
}
pub struct Managed {
    pub root: PathBuf,
    files: EditorFiles,
    pending: Option<(String, Draft, Option<String>)>,
    applied: Option<(String, ImportResult)>,
    sessions: std::collections::HashMap<String, (String, String)>,
    deleted: Option<(DeleteRequest, DeleteResult)>,
}
impl Managed {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            files: EditorFiles::default(),
            pending: None,
            applied: None,
            sessions: Default::default(),
            deleted: None,
        }
    }
    pub fn open(&mut self, id: &str) -> AppResult<Opened> {
        load_one(&self.root, id)?;
        if self.sessions.len() >= 128 {
            self.files = EditorFiles::default();
            self.sessions.clear();
        }
        let before = fingerprint(&self.root, id)?;
        let opened = self
            .files
            .open(safe_dir(&self.root, id)?.join("learning.json"))?;
        let hash = fingerprint(&self.root, id)?.ok_or_else(unavailable)?;
        if before.as_ref() != Some(&hash) {
            return Err(conflict());
        }
        self.sessions
            .insert(opened.session_id.clone(), (id.into(), hash));
        Ok(opened)
    }
    pub fn save(&mut self, session: &str, draft: &Draft) -> AppResult<SaveOutcome> {
        authoring::build(draft)?;
        let folder = safe_dir(&self.root, &draft.dataset_id)?;
        if folder.exists() {
            let (id, hash) = self.sessions.get(session).ok_or_else(conflict)?;
            if id != &draft.dataset_id || fingerprint(&self.root, id)?.as_ref() != Some(hash) {
                return Err(conflict());
            }
            let original = load_one(&self.root, id)?;
            for item in &draft.items {
                if original.items.iter().any(|old| {
                    old.id == item.id
                        && std::mem::discriminant(&old.criteria)
                            != std::mem::discriminant(&item.criteria)
                }) {
                    return Err(AppError::new(
                        "ValidationError",
                        "문항 유형을 바꾸려면 새 문항으로 만들어주세요.",
                        false,
                    ));
                }
            }
            let outcome = self.files.save(session, draft)?;
            self.sessions.insert(
                session.into(),
                (
                    id.clone(),
                    fingerprint(&self.root, id)?.ok_or_else(unavailable)?,
                ),
            );
            Ok(outcome)
        } else {
            if !session.is_empty() {
                return Err(conflict());
            }
            let output = authoring::build(draft)?;
            strict(&output.learning, output.supplement.as_deref())?;
            let staging = tempfile::Builder::new()
                .prefix(".new-")
                .tempdir_in(&self.root)?;
            for (name, bytes) in [
                ("learning.json", output.learning.as_bytes()),
                (
                    "supplement.json",
                    output.supplement.as_deref().unwrap_or("").as_bytes(),
                ),
            ] {
                use std::io::Write;
                let mut f = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(staging.path().join(name))?;
                f.write_all(bytes)?;
                f.sync_all()?;
            }
            // Publish only a complete validated pair; rename never replaces an existing dataset.
            fs::rename(staging.path(), &folder).map_err(|_| conflict())?;
            Ok(SaveOutcome {
                status: "saved",
                version: "2.0",
                learning_json: output.learning,
                supplement_json: output.supplement,
                backups: vec![],
                warnings: vec![],
                journal_left: false,
                recovered: None,
            })
        }
    }
    pub fn preview(&mut self, request: ImportRequest) -> AppResult<ImportPreview> {
        self.pending = None;
        let draft = strict(&request.learning_json, request.supplement_json.as_deref())?;
        let hash = fingerprint(&self.root, &draft.dataset_id)?;
        let old = if hash.is_some() {
            Some(load_one(&self.root, &draft.dataset_id)?)
        } else {
            None
        };
        if old.as_ref().is_some_and(|d| {
            draft.items.iter().any(|i| {
                d.items.iter().any(|o| {
                    o.id == i.id
                        && std::mem::discriminant(&o.criteria)
                            != std::mem::discriminant(&i.criteria)
                })
            })
        }) {
            return Err(AppError::validation("items.type.new_id_required"));
        }
        let added = draft
            .items
            .iter()
            .filter(|i| {
                old.as_ref()
                    .is_none_or(|d| !d.items.iter().any(|o| o.id == i.id))
            })
            .count();
        let removed = old.as_ref().map_or(0, |o| {
            o.items
                .iter()
                .filter(|i| !draft.items.iter().any(|n| n.id == i.id))
                .count()
        });
        let changed = old
            .as_ref()
            .is_none_or(|o| authoring::build(o).ok() != authoring::build(&draft).ok());
        let modified = draft
            .items
            .iter()
            .filter(|i| {
                old.as_ref().is_some_and(|o| {
                    o.items.iter().any(|v| {
                        v.id == i.id
                            && (v.question != i.question
                                || v.criteria != i.criteria
                                || v.supplement != i.supplement)
                    })
                })
            })
            .count();
        let preview = ImportPreview {
            token: Uuid::new_v4().to_string(),
            dataset_id: draft.dataset_id.clone(),
            title: draft.title.clone(),
            schema_version: "2.0".into(),
            db_version: 2,
            existing: old.is_some(),
            changed,
            question_count: draft.items.len(),
            added,
            modified,
            deactivated: removed,
        };
        self.pending = Some((preview.token.clone(), draft, hash));
        Ok(preview)
    }
    pub fn apply(&mut self, token: &str) -> AppResult<ImportResult> {
        if let Some((t, result)) = &self.applied {
            if t == token {
                return Ok(result.clone());
            }
        }
        let (t, draft, expected) = self.pending.take().ok_or_else(conflict)?;
        if t != token {
            self.pending = Some((t, draft, expected));
            return Err(conflict());
        }
        let result = (|| {
            if fingerprint(&self.root, &draft.dataset_id)? != expected {
                return Err(conflict());
            }
            let session = if expected.is_some() {
                self.open(&draft.dataset_id)?.session_id
            } else {
                String::new()
            };
            let outcome = self.save(&session, &draft)?;
            Ok(ImportResult {
                dataset_id: draft.dataset_id.clone(),
                changed: outcome.status == "saved",
                question_count: draft.items.len(),
            })
        })();
        match result {
            Ok(result) => {
                self.applied = Some((t, result.clone()));
                Ok(result)
            }
            Err(e) => {
                self.pending = Some((t, draft, expected));
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        assessment::AddReviewRequest,
        exam::{CandidateRequest, ExamCategory, StartExamRequest, SubmitExamRequest},
        storage::AppPaths,
        worker::DbWorker,
    };
    use serde_json::json;
    fn draft(id: &str) -> Draft {
        strict(&json!({"schema_version":"2.0","dataset_id":id,"title":"Synthetic","items":[{"id":"one","type":"short_answer","question":"Synthetic question","answer":"alpha"}]}).to_string(),None).unwrap()
    }
    fn fixture() -> (tempfile::TempDir, AppPaths, DbWorker) {
        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths {
            db_dir: temp.path().join("records"),
            initial_dir: temp.path().join("data"),
        };
        let worker = DbWorker::start(paths.clone(), None).unwrap();
        (temp, paths, worker)
    }
    fn import(w: &DbWorker, d: &Draft) -> ImportResult {
        let output = authoring::build(d).unwrap();
        let p = w
            .preview_import(ImportRequest {
                learning_json: output.learning,
                supplement_json: output.supplement,
            })
            .unwrap();
        w.apply_import(p.token).unwrap()
    }
    fn request() -> StartExamRequest {
        StartExamRequest {
            exam_id: Uuid::new_v4().to_string(),
            dataset_ids: vec!["synthetic".into()],
            category_filters: Default::default(),
            count_mode: "all".into(),
            count: None,
            order_mode: "ordered".into(),
            review_mode: "general".into(),
        }
    }

    #[test]
    fn category_scope_matches_preview_and_exam_modes_and_survives_reopening() {
        let (_temp, paths, worker) = fixture();
        let mut material = draft("synthetic");
        material.items.clear();
        for (id, category) in [
            ("outside", "Other"),
            ("first", " Core "),
            ("second", "Core"),
        ] {
            let mut item = draft("synthetic").items.remove(0);
            item.id = id.into();
            item.supplement.insert("category".into(), json!(category));
            material.items.push(item);
        }
        import(&worker, &material);
        let mut other = draft("other");
        other.items[0]
            .supplement
            .insert("category".into(), json!("Core"));
        import(&worker, &other);
        for item in ["outside", "second"] {
            worker
                .add_review(AddReviewRequest {
                    dataset_id: "synthetic".into(),
                    item_id: item.into(),
                    expected_progress_revision: 0,
                    request_id: Uuid::new_v4().to_string(),
                })
                .unwrap();
        }
        let mut settings = request();
        settings
            .category_filters
            .insert("synthetic".into(), vec![ExamCategory::Named("Core".into())]);
        let preview = |mode: &str| {
            worker
                .preview_candidates(CandidateRequest {
                    dataset_ids: settings.dataset_ids.clone(),
                    category_filters: settings.category_filters.clone(),
                    review_mode: mode.into(),
                })
                .unwrap()
        };
        assert_eq!(preview("general").candidate_count, 2);
        assert_eq!(preview("wrong_only").candidate_count, 1);
        assert_eq!(preview("wrong_first").total_count, 2);
        let items = |session: crate::exam::ExamSession| {
            session
                .items
                .into_iter()
                .map(|item| item.item_id)
                .collect::<Vec<_>>()
        };
        let ordered = worker.start_exam(settings.clone()).unwrap();
        assert_eq!(items(ordered), ["first", "second"]);
        assert_eq!(
            items(worker.start_exam(settings.clone()).unwrap()),
            ["first", "second"]
        );
        let reopened = DbWorker::start(paths, None).unwrap();
        assert_eq!(
            reopened
                .exam_session(settings.exam_id.clone())
                .unwrap()
                .settings,
            settings
        );
        let wrong_first = StartExamRequest {
            exam_id: Uuid::new_v4().to_string(),
            review_mode: "wrong_first".into(),
            count_mode: "count".into(),
            count: Some(1),
            ..settings.clone()
        };
        assert_eq!(items(worker.start_exam(wrong_first).unwrap()), ["second"]);
        let only_wrong = StartExamRequest {
            exam_id: Uuid::new_v4().to_string(),
            review_mode: "wrong_only".into(),
            ..settings.clone()
        };
        assert_eq!(items(worker.start_exam(only_wrong).unwrap()), ["second"]);
        let shuffled = StartExamRequest {
            exam_id: Uuid::new_v4().to_string(),
            order_mode: "random".into(),
            ..settings
        };
        let mut shuffled = items(worker.start_exam(shuffled).unwrap());
        shuffled.sort();
        assert_eq!(shuffled, ["first", "second"]);
        assert_eq!(
            items(worker.start_exam(request()).unwrap()),
            ["outside", "first", "second"]
        );
    }

    #[test]
    fn missing_and_invalid_categories_are_selectable_without_widening_stale_filters() {
        let (_temp, paths, worker) = fixture();
        let mut material = draft("synthetic");
        let mut item = material.items[0].clone();
        item.id = "malformed".into();
        material.items.push(item);
        import(&worker, &material);
        let file = paths.initial_dir.join("synthetic/supplement.json");
        fs::write(file, json!({"schema_version":"2.0","dataset_id":"synthetic","items":[{"id":"malformed","category":["Old label"]}]}).to_string()).unwrap();
        let summary = &worker.datasets().unwrap()[0];
        assert_eq!(summary.question_count, 2);
        assert_eq!(
            summary
                .categories
                .iter()
                .map(|group| (&group.category, group.question_count))
                .collect::<Vec<_>>(),
            [
                (&ExamCategory::Unclassified, 1),
                (&ExamCategory::Invalid, 1)
            ]
        );
        for (category, expected) in [
            (ExamCategory::Unclassified, "one"),
            (ExamCategory::Invalid, "malformed"),
        ] {
            let mut settings = request();
            settings
                .category_filters
                .insert("synthetic".into(), vec![category]);
            let session = worker.start_exam(settings).unwrap();
            assert_eq!(session.items.len(), 1);
            assert_eq!(session.items[0].item_id, expected);
        }
        let mut stale = request();
        stale.category_filters.insert(
            "synthetic".into(),
            vec![ExamCategory::Named("Missing".into())],
        );
        assert_eq!(
            worker
                .preview_candidates(CandidateRequest {
                    dataset_ids: stale.dataset_ids.clone(),
                    category_filters: stale.category_filters.clone(),
                    review_mode: "general".into(),
                })
                .err()
                .unwrap()
                .code,
            "CategoryUnavailable"
        );
        assert_eq!(
            worker.start_exam(stale).err().unwrap().code,
            "CategoryUnavailable"
        );
    }
    #[test]
    fn fresh_records_have_no_material_tables_and_never_touch_old_database() {
        let (_t, paths, w) = fixture();
        fs::create_dir_all(&paths.db_dir).unwrap();
        let old = paths.db_dir.join("study.db");
        fs::write(&old, b"synthetic old database - must not open").unwrap();
        assert_eq!(w.status().unwrap().question_count, 0);
        import(&w, &draft("synthetic"));
        assert_eq!(w.datasets().unwrap().len(), 1);
        let db = rusqlite::Connection::open_with_flags(
            paths.db_dir.join("learning-records.db"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let n:i64=db.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('datasets','items','supplements','item_learning_links')",[],|r|r.get(0)).unwrap();
        assert_eq!(n, 0);
        assert_eq!(
            fs::read(&old).unwrap(),
            b"synthetic old database - must not open"
        );
        assert!(!paths.db_dir.join("material-sources.json").exists());
    }
    #[test]
    fn create_edit_and_restart_read_managed_json_and_keep_record_snapshots() {
        let (_t, paths, w) = fixture();
        w.save_material(String::new(), draft("synthetic")).unwrap();
        let s = w.start_exam(request()).unwrap();
        let mut opened = w.open_material("synthetic".into()).unwrap();
        opened.draft.items[0].question = "Synthetic revised".into();
        opened.draft.items[0].criteria = crate::learning_format::Criteria::ShortAnswer {
            answer: "beta".into(),
            accepted_answers: vec![],
        };
        let save = w.save_material(opened.session_id, opened.draft).unwrap();
        assert_eq!(save.backups.len(), 2);
        assert_eq!(
            w.exam_session(s.exam_id.clone()).unwrap().items[0].question,
            "Synthetic question"
        );
        w.submit_exam(SubmitExamRequest {
            exam_id: s.exam_id.clone(),
            revision: 1,
            current_position: 0,
            responses: vec!["alpha".into()],
        })
        .unwrap();
        w.complete_exam(s.exam_id.clone()).unwrap();
        assert_eq!(
            w.assessment_view(s.exam_id.clone()).unwrap().counts.correct,
            1
        );
        assert_eq!(
            w.start_exam(request()).unwrap().items[0].question,
            "Synthetic revised"
        );
        let other = DbWorker::start(paths, None).unwrap();
        assert_eq!(other.assessment_view(s.exam_id).unwrap().counts.correct, 1);
    }
    #[test]
    fn duplicate_import_requires_preview_and_same_token_retry_is_idempotent() {
        let (_t, _, w) = fixture();
        import(&w, &draft("synthetic"));
        let mut d = draft("synthetic");
        d.title = "Synthetic updated".into();
        let o = authoring::build(&d).unwrap();
        let p = w
            .preview_import(ImportRequest {
                learning_json: o.learning,
                supplement_json: o.supplement,
            })
            .unwrap();
        assert!(p.existing && p.changed);
        assert_eq!(w.datasets().unwrap()[0].title, "Synthetic");
        let result = w.apply_import(p.token.clone()).unwrap();
        assert!(result.changed);
        assert_eq!(w.apply_import(p.token).unwrap().dataset_id, "synthetic");
        assert_eq!(w.datasets().unwrap().len(), 1);
    }
    #[test]
    fn external_change_rejects_import_and_editor_without_overwriting() {
        let (_t, paths, w) = fixture();
        import(&w, &draft("synthetic"));
        let mut opened = w.open_material("synthetic".into()).unwrap();
        let output = authoring::build(&draft("synthetic")).unwrap();
        let p = w
            .preview_import(ImportRequest {
                learning_json: output.learning,
                supplement_json: output.supplement,
            })
            .unwrap();
        let file = paths.initial_dir.join("synthetic/learning.json");
        let bytes = fs::read(&file).unwrap();
        fs::write(&file, [bytes.as_slice(), b" "].concat()).unwrap();
        let changed = fs::read(&file).unwrap();
        assert_eq!(
            w.apply_import(p.token).err().unwrap().code,
            "ImportConflict"
        );
        opened.draft.title = "Other".into();
        assert_eq!(
            w.save_material(opened.session_id, opened.draft)
                .unwrap_err()
                .code,
            "ImportConflict"
        );
        assert_eq!(fs::read(file).unwrap(), changed);
    }
    #[test]
    fn inline_edit_checks_displayed_hash_and_preserves_supplements_links() {
        let (_t, paths, w) = fixture();
        let mut d = draft("synthetic");
        d.items[0]
            .supplement
            .insert("examples".into(), json!(["Synthetic example"]));
        d.learning_links = serde_json::from_value(
            json!([{"item_id":"one","prerequisites":[{"dataset_id":"missing","item_id":"two"}]}]),
        )
        .unwrap();
        import(&w, &d);
        let page = w
            .study_materials(crate::study_material::StudyRequest {
                dataset_id: None,
                category: None,
                item_id: None,
                search: String::new(),
                offset: 0,
                limit: 20,
            })
            .unwrap();
        let i = &page.items[0];
        let edit = || crate::authoring::inline::InlineEdit {
            expected_hash: i.material_hash.clone(),
            dataset_id: i.dataset_id.clone(),
            item_id: i.item_id.clone(),
            question: "Revised".into(),
            criteria: i.criteria.clone(),
            explanation: Some("Synthetic explanation".into()),
        };
        w.edit_item(edit()).unwrap();
        assert_eq!(w.edit_item(edit()).unwrap_err().code, "FileConflict");
        let saved = load_one(&paths.initial_dir, "synthetic").unwrap();
        assert_eq!(
            saved.items[0].supplement["examples"],
            json!(["Synthetic example"])
        );
        assert_eq!(saved.learning_links.len(), 1);
    }

    #[test]
    fn study_field_and_item_filters_are_scoped_before_counting_and_paging() {
        use crate::study_material::StudyRequest;
        let (_temp, paths, worker) = fixture();
        let mut material = draft("synthetic");
        material.items.clear();
        for (id, field) in [
            ("one", " Core "),
            ("two", "Core"),
            ("three", "Core"),
            ("other", "Other"),
            ("blank", " "),
            ("invalid", "Other"),
        ] {
            let mut item = draft("synthetic").items.remove(0);
            item.id = id.into();
            item.question = format!("Synthetic {id}");
            item.supplement.insert("category".into(), json!(field));
            material.items.push(item);
        }
        import(&worker, &material);
        let mut other = draft("other");
        other.items[0]
            .supplement
            .insert("category".into(), json!("Core"));
        import(&worker, &other);
        let path = paths.initial_dir.join("synthetic/supplement.json");
        let mut supplement: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        for item in supplement["items"].as_array_mut().unwrap() {
            if item["id"] == "invalid" {
                item["category"] = json!(["Invalid"]);
            }
        }
        fs::write(path, supplement.to_string()).unwrap();
        let request = |category, search: &str, offset, item_id: Option<String>| StudyRequest {
            dataset_id: Some("synthetic".into()),
            category,
            item_id,
            search: search.into(),
            offset,
            limit: 2,
        };
        let core = Some(ExamCategory::Named("Core".into()));
        let page = worker
            .study_materials(request(core.clone(), "", 2, None))
            .unwrap();
        assert_eq!((page.total, page.offset, page.items.len()), (3, 2, 1));
        assert_eq!(page.items[0].item_id, "three");
        let found = worker
            .study_materials(request(core, "TWO", 0, None))
            .unwrap();
        assert_eq!(found.total, 1);
        assert_eq!(found.items[0].item_id, "two");
        for (category, id) in [
            (ExamCategory::Unclassified, "blank"),
            (ExamCategory::Invalid, "invalid"),
        ] {
            let page = worker
                .study_materials(request(Some(category), "", 0, None))
                .unwrap();
            assert_eq!(page.total, 1);
            assert_eq!(page.items[0].item_id, id);
        }
        let all = worker.study_materials(request(None, "", 0, None)).unwrap();
        assert_eq!(all.total, 6);
        let exact = worker
            .study_materials(request(None, "", 0, Some("one".into())))
            .unwrap();
        assert_eq!(exact.total, 1);
        assert_eq!(exact.items[0].dataset_id, "synthetic");
        let unknown = worker
            .study_materials(request(
                Some(ExamCategory::Named("Removed".into())),
                "",
                0,
                None,
            ))
            .unwrap();
        assert_eq!(unknown.total, 0);
    }

    #[test]
    fn submitting_saved_attempt_and_editing_current_answer_preserves_snapshot_and_assessment() {
        use crate::study_material::StudyRequest;
        let (_temp, paths, worker) = fixture();
        let mut material = draft("synthetic");
        let mut blank = material.items[0].clone();
        blank.id = "blank".into();
        material.items.push(blank);
        import(&worker, &material);
        import(&worker, &draft("other")); // Duplicate item ID in another dataset.
        let start = worker.start_exam(request()).unwrap();
        worker
            .save_progress(SubmitExamRequest {
                exam_id: start.exam_id.clone(),
                revision: 1,
                current_position: 1,
                responses: vec!["alpha".into(), "".into()],
            })
            .unwrap();
        let reopened = DbWorker::start(paths, None).unwrap();
        let saved = reopened.exam_session(start.exam_id).unwrap();
        let submit = SubmitExamRequest {
            exam_id: saved.exam_id.clone(),
            revision: saved.revision,
            current_position: saved.current_position,
            responses: saved
                .items
                .iter()
                .map(|item| item.response_text.clone())
                .collect(),
        };
        reopened.submit_exam(submit).unwrap();
        reopened.complete_exam(saved.exam_id.clone()).unwrap();
        reopened.complete_exam(saved.exam_id.clone()).unwrap();
        assert!(reopened.pending_exams().unwrap().is_empty());
        let view = reopened.assessment_view(saved.exam_id.clone()).unwrap();
        assert_eq!((view.counts.correct, view.counts.incorrect), (1, 1));
        assert_eq!(
            view.items[1].incorrect_reason.as_deref(),
            Some("unanswered")
        );
        let result = &view.items[0];
        let lookup = || StudyRequest {
            dataset_id: Some(result.dataset_id.clone()),
            item_id: Some(result.item_id.clone()),
            category: None,
            search: String::new(),
            offset: 0,
            limit: 1,
        };
        let page = reopened.study_materials(lookup()).unwrap();
        let item = &page.items[0];
        reopened
            .edit_item(crate::authoring::inline::InlineEdit {
                expected_hash: item.material_hash.clone(),
                dataset_id: item.dataset_id.clone(),
                item_id: item.item_id.clone(),
                question: item.question.clone(),
                criteria: crate::learning_format::Criteria::ShortAnswer {
                    answer: "beta".into(),
                    accepted_answers: vec![],
                },
                explanation: Some("Synthetic updated explanation".into()),
            })
            .unwrap();
        let current = reopened.study_materials(lookup()).unwrap();
        assert_eq!(
            current.items[0].explanation.as_deref(),
            Some("Synthetic updated explanation")
        );
        assert_ne!(current.items[0].criteria, result.criteria);
        let after = reopened.assessment_view(saved.exam_id).unwrap();
        assert_eq!(after.items[0].criteria, result.criteria);
        assert_eq!(after.items[0].response_text, result.response_text);
        assert_eq!(after.items[0].judgement, result.judgement);
        assert_eq!(after.result_revision, view.result_revision);
        let other = reopened
            .study_materials(StudyRequest {
                dataset_id: Some("other".into()),
                ..lookup()
            })
            .unwrap();
        assert_eq!(other.items[0].criteria, result.criteria);
    }
    #[test]
    fn corrupt_or_deleted_material_does_not_block_other_material_or_history() {
        let (_t, paths, w) = fixture();
        import(&w, &draft("synthetic"));
        import(&w, &draft("other"));
        let s = w.start_exam(request()).unwrap();
        fs::write(
            paths.initial_dir.join("synthetic/learning.json"),
            b"invalid",
        )
        .unwrap();
        assert_eq!(w.datasets().unwrap().len(), 1);
        assert!(w.status().unwrap().notice.is_some());
        assert!(w.start_exam(request()).is_err());
        assert_eq!(w.exam_session(s.exam_id).unwrap().items.len(), 1);
    }
    #[test]
    fn invalid_ids_versions_and_missing_token_cannot_publish() {
        let (_t, paths, w) = fixture();
        for (id, v) in [("../outside", "2.0"), ("synthetic", "1.0")] {
            let raw = json!({"schema_version":v,"dataset_id":id,"title":"Synthetic","items":[{"id":"one","type":"short_answer","question":"Synthetic","answer":"alpha"}]});
            assert!(w
                .preview_import(ImportRequest {
                    learning_json: raw.to_string(),
                    supplement_json: None
                })
                .is_err());
        }
        assert!(w.apply_import(Uuid::new_v4().to_string()).is_err());
        assert_eq!(w.datasets().unwrap().len(), 0);
        assert!(!paths.initial_dir.join("synthetic").exists());
    }
    #[test]
    fn deployment_validation_counts_current_material_without_creating_records() {
        let (temp, paths, w) = fixture();
        import(&w, &draft("synthetic"));
        let before = fs::read(paths.initial_dir.join("synthetic/learning.json")).unwrap();
        assert_eq!(validate_directory(&paths.initial_dir).unwrap(), (1, 1));
        assert_eq!(
            fs::read(paths.initial_dir.join("synthetic/learning.json")).unwrap(),
            before
        );
        assert!(!paths.initial_dir.join("study.db").exists());
        assert!(!paths.initial_dir.join("learning-records.db").exists());
        let missing = temp.path().join("missing-data");
        assert!(validate_directory(&missing).is_err());
        assert!(!missing.exists());
    }
    #[test]
    fn portable_records_copy_includes_wal_and_preserves_the_source_and_local_precedence() {
        let (temp, old, worker) = fixture();
        import(&worker, &draft("synthetic"));
        let source = old.db_dir.join("learning-records.db");
        let writer = rusqlite::Connection::open(&source).unwrap();
        writer
            .execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;")
            .unwrap();
        let pending = worker.start_exam(request()).unwrap();
        worker
            .save_progress(SubmitExamRequest {
                exam_id: pending.exam_id.clone(),
                revision: 1,
                current_position: 0,
                responses: vec!["alpha".into()],
            })
            .unwrap();
        assert!(
            fs::metadata(old.db_dir.join("learning-records.db-wal"))
                .unwrap()
                .len()
                > 0
        );
        let source_before = fs::read(&source).unwrap();

        let portable = AppPaths::portable(&temp.path().join("portable"));
        let first = DbWorker::start(portable.clone(), Some(old.db_dir.clone())).unwrap();
        assert_eq!(first.status().unwrap().question_count, 0);
        let resumed = first.exam_session(pending.exam_id.clone()).unwrap();
        assert_eq!(resumed.items[0].response_text, "alpha");
        assert_eq!(resumed.revision, 1);
        first
            .submit_exam(SubmitExamRequest {
                exam_id: pending.exam_id.clone(),
                revision: 2,
                current_position: 0,
                responses: vec!["alpha".into()],
            })
            .unwrap();
        first.complete_exam(pending.exam_id.clone()).unwrap();
        assert_eq!(fs::read(&source).unwrap(), source_before);
        assert_eq!(
            worker.exam_session(pending.exam_id.clone()).unwrap().status,
            "in_progress"
        );
        assert!(!portable.initial_dir.join("learning-records.db").exists());
        drop(first);

        let reopened = DbWorker::start(portable, Some(old.db_dir)).unwrap();
        assert_eq!(
            reopened
                .assessment_view(pending.exam_id)
                .unwrap()
                .counts
                .correct,
            1
        );
    }

    #[test]
    fn portable_records_copy_failure_keeps_source_and_does_not_create_empty_records() {
        let temp = tempfile::tempdir().unwrap();
        let previous = temp.path().join("previous");
        fs::create_dir(&previous).unwrap();
        let source = previous.join("learning-records.db");
        fs::write(&source, b"synthetic invalid records").unwrap();
        let portable = AppPaths::portable(&temp.path().join("portable"));
        let worker = DbWorker::start(portable.clone(), Some(previous)).unwrap();
        assert_eq!(worker.status().err().unwrap().code, "RecordsCopyFailed");
        assert!(!portable.db_dir.join("learning-records.db").exists());
        assert_eq!(fs::read(&source).unwrap(), b"synthetic invalid records");
    }

    #[test]
    fn worker_deletion_keeps_completed_and_pending_exam_snapshots() {
        let (_t, paths, w) = fixture();
        import(&w, &draft("synthetic"));
        import(&w, &draft("other"));
        let completed = w.start_exam(request()).unwrap();
        w.submit_exam(SubmitExamRequest {
            exam_id: completed.exam_id.clone(),
            revision: 1,
            current_position: 0,
            responses: vec!["alpha".into()],
        })
        .unwrap();
        w.complete_exam(completed.exam_id.clone()).unwrap();
        let pending = w.start_exam(request()).unwrap();
        let p = w.preview_delete("synthetic".into()).unwrap();
        w.delete_material(DeleteRequest {
            request_id: Uuid::new_v4().to_string(),
            dataset_id: p.dataset_id,
            expected_hash: p.expected_hash,
        })
        .unwrap();
        assert!(!paths.initial_dir.join("synthetic").exists());
        assert_eq!(w.datasets().unwrap().len(), 1);
        assert_eq!(
            w.assessment_view(completed.exam_id).unwrap().counts.correct,
            1
        );
        assert_eq!(
            w.exam_session(pending.exam_id.clone()).unwrap().items.len(),
            1
        );
        w.submit_exam(SubmitExamRequest {
            exam_id: pending.exam_id.clone(),
            revision: 1,
            current_position: 0,
            responses: vec!["alpha".into()],
        })
        .unwrap();
        w.complete_exam(pending.exam_id.clone()).unwrap();
        assert_eq!(
            w.assessment_view(pending.exam_id).unwrap().counts.correct,
            1
        );
        assert!(w.start_exam(request()).is_err());
    }
    #[test]
    fn deployment_validation_rejects_invalid_answer_and_pending_save_without_repair() {
        let (_temp, paths, w) = fixture();
        import(&w, &draft("synthetic"));
        let folder = paths.initial_dir.join("synthetic");
        let file = folder.join("learning.json");
        let bytes = fs::read(&file).unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        value["items"][0]["answer"] = json!("one two three four five");
        fs::write(&file, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(validate_directory(&paths.initial_dir).is_err());
        fs::write(&file, &bytes).unwrap();
        fs::create_dir(folder.join("version")).unwrap();
        let journal = folder.join("version/.learning.save-pending.json");
        fs::write(&journal, b"Synthetic pending marker").unwrap();
        assert!(validate_directory(&paths.initial_dir).is_err());
        assert_eq!(fs::read(&journal).unwrap(), b"Synthetic pending marker");
        assert_eq!(fs::read(&file).unwrap(), bytes);
    }
    #[test]
    fn clearing_last_supplement_and_link_is_saved_not_merged_from_old_content() {
        let (_t, paths, w) = fixture();
        let mut d = draft("synthetic");
        d.items[0]
            .supplement
            .insert("explanation".into(), json!("Synthetic"));
        d.learning_links =
            serde_json::from_value(json!([{"item_id":"one","prerequisites":[]}])).unwrap();
        import(&w, &d);
        let mut opened = w.open_material("synthetic".into()).unwrap();
        opened.draft.items[0].supplement.clear();
        opened.draft.learning_links.clear();
        w.save_material(opened.session_id, opened.draft).unwrap();
        let d = load_one(&paths.initial_dir, "synthetic").unwrap();
        assert!(d.items[0].supplement.is_empty());
        assert!(d.learning_links.is_empty());
    }
    #[test]
    fn managed_mixed_assessment_foundation_manual_review_and_three_correct_still_work() {
        use crate::assessment::{AddReviewRequest, Judgement, SetAssessmentRequest};
        let (_t, paths, w) = fixture();
        let mut d = draft("synthetic");
        let mut description = d.items[0].clone();
        description.id = "description".into();
        description.criteria = crate::learning_format::Criteria::Descriptive {
            reference_answer: "Synthetic reference".into(),
            key_points: vec!["Synthetic point".into()],
        };
        d.items.push(description);
        d.learning_links=serde_json::from_value(json!([{"item_id":"description","prerequisites":[{"dataset_id":"synthetic","item_id":"one"}]}])).unwrap();
        import(&w, &d);
        let s = w.start_exam(request()).unwrap();
        w.submit_exam(SubmitExamRequest {
            exam_id: s.exam_id.clone(),
            revision: 1,
            current_position: 0,
            responses: vec!["alpha".into(), "Synthetic response".into()],
        })
        .unwrap();
        w.complete_exam(s.exam_id.clone()).unwrap();
        let view = w.assessment_view(s.exam_id.clone()).unwrap();
        assert_eq!(view.counts.correct, 1);
        assert_eq!(view.counts.ungraded, 1);
        let links = w.foundation_links(s.exam_id.clone(), 1).unwrap();
        assert_eq!(links.len(), 1);
        assert!(links[0].issue.is_none());
        w.add_review(AddReviewRequest {
            request_id: Uuid::new_v4().to_string(),
            dataset_id: "synthetic".into(),
            item_id: "one".into(),
            expected_progress_revision: links[0].progress_revision,
        })
        .unwrap();
        w.set_assessment(SetAssessmentRequest {
            request_id: Uuid::new_v4().to_string(),
            exam_id: s.exam_id.clone(),
            position: 1,
            judgement: Judgement::Partial,
            expected_revision: view.items[1].assessment_revision,
            note: None,
        })
        .unwrap();
        assert_eq!(
            w.assessment_view(s.exam_id.clone()).unwrap().counts.partial,
            1
        );
        for _ in 0..3 {
            let s = w.start_exam(request()).unwrap();
            w.submit_exam(SubmitExamRequest {
                exam_id: s.exam_id.clone(),
                revision: 1,
                current_position: 0,
                responses: vec!["alpha".into(), String::new()],
            })
            .unwrap();
            w.complete_exam(s.exam_id).unwrap();
        }
        // The descriptive unanswered item remains a target; the basic item is released after 3 correct.
        let links = w.foundation_links(s.exam_id.clone(), 1).unwrap();
        assert!(!links[0].is_review_target);
        fs::rename(
            paths.initial_dir.join("synthetic"),
            paths.initial_dir.join(".removed-synthetic"),
        )
        .unwrap();
        assert!(w.assessment_view(s.exam_id).is_ok());
    }
    #[test]
    fn backup_failure_keeps_managed_json_and_noop_does_not_create_backup() {
        let (_t, paths, w) = fixture();
        w.save_material(String::new(), draft("synthetic")).unwrap();
        let mut opened = w.open_material("synthetic".into()).unwrap();
        assert_eq!(
            w.save_material(opened.session_id.clone(), opened.draft.clone())
                .unwrap()
                .status,
            "unchanged"
        );
        let folder = paths.initial_dir.join("synthetic");
        let before = fs::read(folder.join("learning.json")).unwrap();
        fs::write(folder.join("version"), b"Synthetic blocker").unwrap();
        opened.draft.title = "Changed".into();
        assert!(w.save_material(opened.session_id, opened.draft).is_err());
        assert_eq!(fs::read(folder.join("learning.json")).unwrap(), before);
    }
}
