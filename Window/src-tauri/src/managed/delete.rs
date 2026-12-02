use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DeleteRequest {
    pub request_id: String,
    pub dataset_id: String,
    pub expected_hash: String,
}
#[derive(Serialize)]
pub struct DeletePreview {
    pub dataset_id: String,
    pub title: String,
    pub question_count: usize,
    pub expected_hash: String,
}
#[derive(Clone, Serialize)]
pub struct DeleteResult {
    pub dataset_id: String,
    pub files_removed: bool,
}

impl Managed {
    pub fn preview_delete(&mut self, id: &str) -> AppResult<DeletePreview> {
        let opened = self.open(id)?;
        let (_, hash) = self.sessions.get(&opened.session_id).ok_or_else(conflict)?;
        Ok(DeletePreview {
            dataset_id: id.into(),
            title: opened.draft.title,
            question_count: opened.draft.items.len(),
            expected_hash: hash.clone(),
        })
    }
    pub fn delete(&mut self, request: DeleteRequest) -> AppResult<DeleteResult> {
        self.delete_with(request, &mut |path| fs::remove_dir_all(path).is_ok())
    }
    fn delete_with(
        &mut self,
        request: DeleteRequest,
        cleanup: &mut dyn FnMut(&Path) -> bool,
    ) -> AppResult<DeleteResult> {
        crate::exam::validate_exam_id(&request.request_id)?;
        if !is_valid_id(&request.dataset_id)
            || request.expected_hash.len() != 64
            || !request.expected_hash.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(AppError::validation("delete_request"));
        }
        if let Some((old, result)) = &self.deleted {
            if old.request_id == request.request_id {
                return if old == &request {
                    Ok(result.clone())
                } else {
                    Err(conflict())
                };
            }
        }
        let folder = safe_dir(&self.root, &request.dataset_id)?;
        if fingerprint(&self.root, &request.dataset_id)?.as_deref() != Some(&request.expected_hash)
        {
            return Err(conflict());
        }
        check_files(&folder)?;
        let root = self.root.canonicalize()?;
        let removed = root.join(format!(".delete-{}", request.request_id));
        // Resolved paths stay under the managed root; an existing target is never replaced.
        if folder.parent() != Some(root.as_path())
            || removed.parent() != Some(root.as_path())
            || removed.exists()
        {
            return Err(conflict());
        }
        fs::rename(&folder, &removed)?;
        // Logical removal is atomic; a cleanup failure never republishes partial material.
        let result = DeleteResult {
            dataset_id: request.dataset_id.clone(),
            files_removed: cleanup(&removed),
        };
        self.sessions.retain(|_, (id, _)| id != &request.dataset_id);
        if self
            .pending
            .as_ref()
            .is_some_and(|(_, d, _)| d.dataset_id == request.dataset_id)
        {
            self.pending = None;
        }
        self.deleted = Some((request, result.clone()));
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn material() -> Draft {
        strict(r#"{"schema_version":"2.0","dataset_id":"synthetic","title":"Synthetic","items":[{"id":"one","type":"short_answer","question":"Synthetic","answer":"alpha"}]}"#,None).unwrap()
    }
    #[test]
    fn failed_cleanup_stays_excluded_and_reports_incomplete_disk_removal() {
        let t = tempfile::tempdir().unwrap();
        let mut m = Managed::new(t.path().join("data"));
        m.save("", &material()).unwrap();
        let p = m.preview_delete("synthetic").unwrap();
        let id = Uuid::new_v4().to_string();
        let r = m
            .delete_with(
                DeleteRequest {
                    request_id: id.clone(),
                    dataset_id: p.dataset_id,
                    expected_hash: p.expected_hash,
                },
                &mut |_| false,
            )
            .unwrap();
        assert!(!r.files_removed);
        assert!(!m.root.join("synthetic").exists());
        assert!(m.root.join(format!(".delete-{id}")).exists());
        assert!(scan(&m.root).unwrap().0.is_empty());
        assert_eq!(validate_directory(&m.root).unwrap(), (0, 0));
    }
    #[test]
    fn invalid_requests_and_existing_tombstone_never_remove_material() {
        let t = tempfile::tempdir().unwrap();
        let mut m = Managed::new(t.path().join("data"));
        m.save("", &material()).unwrap();
        let p = m.preview_delete("synthetic").unwrap();
        let id = Uuid::new_v4().to_string();
        let request = DeleteRequest {
            request_id: id.clone(),
            dataset_id: p.dataset_id,
            expected_hash: p.expected_hash,
        };
        fs::create_dir(m.root.join(format!(".delete-{id}"))).unwrap();
        assert!(m.delete(request.clone()).is_err());
        let mut invalid = request.clone();
        invalid.dataset_id = "../outside".into();
        assert!(m.delete(invalid).is_err());
        let mut invalid = request;
        invalid.request_id = Uuid::nil().to_string();
        assert!(m.delete(invalid).is_err());
        assert!(load_one(&m.root, "synthetic").is_ok());
    }
    #[test]
    fn delete_rejects_changed_files_and_retries_without_touching_other_material() {
        let t = tempfile::tempdir().unwrap();
        let mut m = Managed::new(t.path().join("data"));
        let raw = r#"{"schema_version":"2.0","dataset_id":"synthetic","title":"Synthetic","items":[{"id":"one","type":"short_answer","question":"Synthetic question","answer":"alpha"}]}"#;
        let d = strict(raw, None).unwrap();
        m.save("", &d).unwrap();
        let mut other = d.clone();
        other.dataset_id = "other".into();
        m.save("", &other).unwrap();
        let p = m.preview_delete("synthetic").unwrap();
        let file = m.root.join("synthetic/learning.json");
        let before = fs::read(&file).unwrap();
        fs::write(&file, [before.as_slice(), b" "].concat()).unwrap();
        let request = DeleteRequest {
            request_id: Uuid::new_v4().to_string(),
            dataset_id: p.dataset_id,
            expected_hash: p.expected_hash,
        };
        assert!(m.delete(request).is_err());
        assert!(file.exists());
        let p = m.preview_delete("synthetic").unwrap();
        let opened = m.open("synthetic").unwrap();
        let request = DeleteRequest {
            request_id: Uuid::new_v4().to_string(),
            dataset_id: p.dataset_id,
            expected_hash: p.expected_hash,
        };
        assert!(m.delete(request.clone()).unwrap().files_removed);
        assert!(m.delete(request).unwrap().files_removed);
        assert!(!m.root.join("synthetic").exists());
        assert!(load_one(&m.root, "other").is_ok());
        assert!(m.save(&opened.session_id, &opened.draft).is_err());
        assert!(m.preview_delete("../outside").is_err());
        assert!(!t.path().join("outside").exists());
    }
}
