//! Managed material commands. External files are read-only inputs; saves use app-owned folders.
use super::{
    files::{Opened, SaveOutcome},
    inline::{InlineEdit, InlineResult},
    validate, Draft, Report,
};
use crate::{
    error::{AppError, AppResult},
    run_db,
    worker::DbWorker,
};
use std::path::PathBuf;
/// `save_name`이 있으면 저장 대화상자, 없으면 열기 대화상자.
async fn choose(
    window: &tauri::WebviewWindow,
    save_name: Option<String>,
) -> AppResult<Option<PathBuf>> {
    #[cfg(windows)]
    {
        let owner = window.hwnd().map_err(|_| AppError::inconsistent())?.0 as isize;
        run_db(move || {
            std::thread::spawn(move || super::dialog::pick_file(owner, save_name))
                .join()
                .map_err(|_| {
                    AppError::new(
                        "FileReadFailure",
                        "파일 선택을 완료하지 못했어요. 다시 시도해주세요.",
                        true,
                    )
                })?
        })
        .await
    }
    #[cfg(not(windows))]
    {
        let _ = (window, save_name);
        Err(AppError::new(
            "UnsupportedPlatform",
            "Windows 앱에서 파일을 선택해주세요.",
            false,
        ))
    }
}

#[tauri::command]
pub async fn authoring_open_file(window: tauri::WebviewWindow) -> AppResult<Option<Opened>> {
    let Some(path) = choose(&window, None).await? else {
        return Ok(None);
    };
    run_db(move || {
        let names = super::files::Names::of(
            path.file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(AppError::inconsistent)?,
        )?;
        let _ = names;
        let dir = path.parent().ok_or_else(AppError::inconsistent)?;
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(AppError::inconsistent)?;
        let supplement = dir.join(if stem.eq_ignore_ascii_case("learning") {
            "supplement.json".into()
        } else {
            format!("{stem}.supplement.json")
        });
        let read = |path: &std::path::Path| -> AppResult<String> {
            use std::io::Read;
            let mut bytes = Vec::new();
            std::fs::File::open(path)?
                .take((crate::learning_format::MAX_JSON_BYTES + 1) as u64)
                .read_to_end(&mut bytes)?;
            if bytes.len() > crate::learning_format::MAX_JSON_BYTES {
                return Err(AppError::validation("file_size"));
            }
            String::from_utf8(bytes).map_err(|_| AppError::validation("json"))
        };
        let learning = read(&path)?;
        let supplement = if supplement.exists() {
            Some(read(&supplement)?)
        } else {
            None
        };
        let draft = crate::managed::strict(&learning, supplement.as_deref())?;
        Ok(Some(Opened {
            session_id: String::new(),
            file_name: "외부 파일에서 읽은 초안".into(),
            draft,
            recovered: None,
        }))
    })
    .await
}
#[tauri::command]
pub async fn authoring_open_dataset(
    state: tauri::State<'_, DbWorker>,
    dataset_id: String,
) -> AppResult<Opened> {
    let w = state.inner().clone();
    run_db(move || w.open_material(dataset_id)).await
}
#[tauri::command]
pub async fn authoring_save(
    state: tauri::State<'_, DbWorker>,
    session_id: String,
    draft: Draft,
) -> AppResult<SaveOutcome> {
    let w = state.inner().clone();
    run_db(move || w.save_material(session_id, draft)).await
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PasteRequest {
    pub learning_json: String,
    pub supplement_json: Option<String>,
}
#[tauri::command]
pub async fn authoring_read_paste(request: PasteRequest) -> AppResult<Draft> {
    run_db(move || {
        crate::managed::strict(&request.learning_json, request.supplement_json.as_deref())
    })
    .await
}
#[tauri::command]
pub async fn authoring_validate(draft: Draft) -> AppResult<Report> {
    run_db(move || Ok(validate(&draft))).await
}
#[tauri::command]
pub async fn authoring_preview_save(
    state: tauri::State<'_, DbWorker>,
    draft: Draft,
) -> AppResult<crate::transfer::ImportPreview> {
    let worker = state.inner().clone();
    run_db(move || {
        let output = super::build(&draft)?;
        worker.preview_import(crate::transfer::ImportRequest {
            learning_json: output.learning,
            supplement_json: output.supplement,
        })
    })
    .await
}
#[tauri::command]
pub async fn preview_delete_material(
    state: tauri::State<'_, DbWorker>,
    dataset_id: String,
) -> AppResult<crate::managed::DeletePreview> {
    let w = state.inner().clone();
    run_db(move || w.preview_delete(dataset_id)).await
}
#[tauri::command]
pub async fn delete_material(
    state: tauri::State<'_, DbWorker>,
    request: crate::managed::DeleteRequest,
) -> AppResult<crate::managed::DeleteResult> {
    let w = state.inner().clone();
    run_db(move || w.delete_material(request)).await
}
#[tauri::command]
pub async fn study_edit_item(
    state: tauri::State<'_, DbWorker>,
    request: InlineEdit,
) -> AppResult<InlineResult> {
    let w = state.inner().clone();
    run_db(move || w.edit_item(request)).await
}

/// Export is a copy. It never changes the managed location or overwrites existing files.
#[tauri::command]
pub async fn authoring_export_copy(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, DbWorker>,
    dataset_id: String,
) -> AppResult<bool> {
    let Some(path) = choose(&window, Some("learning.json".into())).await? else {
        return Ok(false);
    };
    let w = state.inner().clone();
    run_db(move || {
        let opened = w.open_material(dataset_id)?;
        export_copy(&path, &opened.draft)?;
        Ok(true)
    })
    .await
}

fn export_copy(path: &std::path::Path, draft: &Draft) -> AppResult<()> {
    use std::io::Write;
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(AppError::inconsistent)?;
    super::files::Names::of(file_name)?;
    let stem = &file_name[..file_name.len() - 5];
    let extra = path.with_file_name(if stem.eq_ignore_ascii_case("learning") {
        "supplement.json".into()
    } else {
        format!("{stem}.supplement.json")
    });
    let output = super::build(draft)?;
    let mut first = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| {
            AppError::new(
                "ExportConflict",
                "기존 파일은 덮어쓰지 않아요. 다른 이름이나 빈 폴더를 골라주세요.",
                false,
            )
        })?;
    let result = (|| {
        let mut second = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&extra)?;
        let result = (|| {
            first.write_all(output.learning.as_bytes())?;
            first.sync_all()?;
            second.write_all(output.supplement.as_deref().unwrap_or("").as_bytes())?;
            second.sync_all()?;
            Ok::<_, std::io::Error>(())
        })();
        drop(second);
        if result.is_err() {
            let _ = std::fs::remove_file(&extra);
        }
        result.map_err(AppError::from)
    })();
    drop(first);
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result
}

#[cfg(test)]
mod export_tests {
    use super::*;
    #[test]
    fn export_is_a_copy_and_never_overwrites_either_destination() {
        let t = tempfile::tempdir().unwrap();
        let raw = r#"{"schema_version":"2.0","dataset_id":"synthetic","title":"Synthetic","items":[{"id":"one","type":"short_answer","question":"Synthetic","answer":"alpha"}]}"#;
        let d = crate::managed::strict(raw, None).unwrap();
        let file = t.path().join("learning.json");
        export_copy(&file, &d).unwrap();
        let original = std::fs::read(&file).unwrap();
        assert!(export_copy(&file, &d).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), original);
        let other = t.path().join("copy.json");
        std::fs::write(t.path().join("copy.supplement.json"), b"Synthetic existing").unwrap();
        assert!(export_copy(&other, &d).is_err());
        assert!(!other.exists());
        assert_eq!(
            std::fs::read(t.path().join("copy.supplement.json")).unwrap(),
            b"Synthetic existing"
        );
    }
}
