//! 자료 ID별 원본 학습 파일 위치(사용자 데이터 폴더의 `material-sources.json`).
//! 경로는 네이티브 대화상자로 고른 파일만 기록한다. 실제 경로가 담긴 사용자 기록이므로 Git·로그에 넣지 않는다.
//! 색인일 뿐이라 읽지 못하면 비어 있는 것으로 보고, 자료 학습 수정 때 파일을 다시 고르게 한다.
use crate::validation::is_valid_id;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct SourceBook {
    file: Option<PathBuf>,
    map: Option<BTreeMap<String, String>>,
    /// 자료 추가에서 고른 학습 파일: 내용 해시 → 경로.
    chosen: HashMap<String, PathBuf>,
    /// 가져오기 미리보기 토큰 → 경로.
    tokens: HashMap<String, PathBuf>,
}

fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

impl SourceBook {
    pub fn at(file: PathBuf) -> Self {
        Self {
            file: Some(file),
            ..Self::default()
        }
    }
    fn map(&mut self) -> &mut BTreeMap<String, String> {
        if self.map.is_none() {
            let loaded = self
                .file
                .as_ref()
                .and_then(|f| fs::read(f).ok())
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            self.map = Some(loaded);
        }
        self.map.as_mut().unwrap()
    }
    fn persist(&mut self) {
        let Some(file) = self.file.clone() else {
            return;
        };
        let Ok(bytes) = serde_json::to_vec_pretty(self.map()) else {
            return;
        };
        let temp = file.with_extension("json.tmp");
        let written = fs::File::create(&temp)
            .and_then(|mut f| f.write_all(&bytes).and_then(|_| f.sync_all()))
            .and_then(|_| fs::rename(&temp, &file));
        if written.is_err() {
            let _ = fs::remove_file(&temp);
        }
    }
    pub fn remember(&mut self, dataset_id: &str, path: &Path) {
        if !is_valid_id(dataset_id) {
            return;
        }
        let value = path.to_string_lossy().into_owned();
        if self.map().get(dataset_id) != Some(&value) {
            self.map().insert(dataset_id.to_owned(), value);
            self.persist();
        }
    }
    /// 기록된 파일이 아직 있을 때만 돌려준다.
    pub fn lookup(&mut self, dataset_id: &str) -> Option<PathBuf> {
        self.map()
            .get(dataset_id)
            .map(PathBuf::from)
            .filter(|p| p.is_file())
    }
    pub fn note_chosen(&mut self, content: &str, path: PathBuf) {
        if self.chosen.len() > 64 {
            self.chosen.clear();
        }
        self.chosen.insert(digest(content), path);
    }
    pub fn note_preview(&mut self, token: &str, learning_json: &str) {
        if let Some(path) = self.chosen.get(&digest(learning_json)).cloned() {
            if self.tokens.len() > 64 {
                self.tokens.clear();
            }
            self.tokens.insert(token.to_owned(), path);
        }
    }
    pub fn note_applied(&mut self, token: &str, dataset_id: &str) {
        if let Some(path) = self.tokens.remove(token) {
            self.remember(dataset_id, &path);
        }
    }
}
