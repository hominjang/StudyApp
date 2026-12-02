//! 자료 학습 카드에서 한 문항을 고치는 규칙. 원본 JSON과 앱 등록 내용이 같을 때만 고친다.
use super::Draft;
use crate::{
    error::{AppError, AppResult},
    learning_format::Criteria,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InlineEdit {
    #[serde(default)]
    pub expected_hash: String,
    pub dataset_id: String,
    pub item_id: String,
    pub question: String,
    pub criteria: Criteria,
    pub explanation: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct InlineResult {
    pub dataset_id: String,
    pub file_changed: bool,
    pub backups: Vec<String>,
}

fn explanation(draft: &Draft, index: usize) -> Option<&str> {
    draft.items[index]
        .supplement
        .get("explanation")
        .and_then(Value::as_str)
}
fn same_kind(a: &Criteria, b: &Criteria) -> bool {
    matches!(
        (a, b),
        (Criteria::ShortAnswer { .. }, Criteria::ShortAnswer { .. })
            | (Criteria::Descriptive { .. }, Criteria::Descriptive { .. })
    )
}

/// 원본 초안(`file`)에서 문항을 찾아 등록 내용(`registered`)과 비교한 뒤 고친다.
/// 유형은 바꾸지 않는다. 검증은 저장 단계에서 한다.
pub fn apply(file: &mut Draft, registered: &Draft, edit: &InlineEdit) -> AppResult<()> {
    if file.dataset_id != edit.dataset_id {
        return Err(AppError::new(
            "DatasetMismatch",
            "기억한 원본 파일이 다른 자료예요. 원본 파일을 다시 골라주세요.",
            false,
        ));
    }
    let not_in_file = || {
        AppError::new(
            "ItemNotInSource",
            "원본 파일에 이 문항이 없어요. 자료 작성·편집에서 원본 파일을 열어 확인해주세요.",
            false,
        )
    };
    let index = file
        .items
        .iter()
        .position(|i| i.id == edit.item_id)
        .ok_or_else(not_in_file)?;
    let current = registered
        .items
        .iter()
        .position(|i| i.id == edit.item_id)
        .ok_or_else(not_in_file)?;
    let (ours, theirs) = (&file.items[index], &registered.items[current]);
    if ours.question != theirs.question
        || ours.criteria != theirs.criteria
        || explanation(file, index) != explanation(registered, current)
    {
        return Err(AppError::new(
            "SourceDiverged",
            "원본 파일과 앱에 등록된 이 문항의 내용이 달라 고치지 않았어요. 자료 작성·편집에서 원본 파일을 열어 어느 쪽을 기준으로 할지 정해주세요.",
            false,
        ));
    }
    if !same_kind(&ours.criteria, &edit.criteria) {
        return Err(AppError::new(
            "ValidationError",
            "자료 학습에서는 문항 유형을 바꿀 수 없어요. 자료 작성·편집을 이용해주세요.",
            false,
        ));
    }
    let item = &mut file.items[index];
    item.question = edit.question.clone();
    item.criteria = edit.criteria.clone();
    match edit.explanation.as_deref() {
        Some(text) if !text.is_empty() => {
            item.supplement
                .insert("explanation".into(), Value::String(text.into()));
        }
        _ => {
            item.supplement.remove("explanation");
        }
    }
    Ok(())
}
