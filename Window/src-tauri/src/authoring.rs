//! 자료 작성·편집: 편집 초안의 검증과 교환 JSON 생성. 파일 입출력은 `files`가 맡는다.
//! 판정 규칙은 여기와 기존 파서에만 두며 화면은 경로·코드만 받는다. 값은 오류에 담지 않는다.
use crate::{
    error::{AppError, AppResult},
    learning_format::{self, Criteria, LearningLink, Stage, MAX_ITEMS, MAX_JSON_BYTES},
    validation::{is_unanswered, is_valid_id, is_white_space},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

pub mod commands;
#[cfg(windows)]
pub mod dialog;
pub mod files;
pub mod inline;
#[cfg(test)]
pub mod sources;
#[cfg(test)]
pub(crate) mod tests;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftItem {
    pub id: String,
    pub question: String,
    pub criteria: Criteria,
    /// `id`를 뺀 보충 payload. 알 수 없는 자유 필드도 그대로 둔다.
    #[serde(default)]
    pub supplement: Map<String, Value>,
    /// 시작 근거(연 파일의 보충 항목 또는 DB 보충 행)에 항목이 있었는지.
    #[serde(default)]
    pub had_supplement: bool,
    /// 1.0 문항의 알 수 없는 필드. 2.0으로는 쓸 수 없다.
    #[serde(default)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    /// 편집을 시작한 근거의 교환 버전. 새 자료는 None.
    pub base_version: Option<String>,
    pub dataset_id: String,
    pub title: String,
    pub items: Vec<DraftItem>,
    #[serde(default)]
    pub dataset_metadata: Option<Value>,
    /// 출발 문항이 목록에 없는(비활성) 연결까지 모두 보존한다.
    #[serde(default)]
    pub learning_links: Vec<LearningLink>,
    #[serde(default)]
    pub extra_learning: Map<String, Value>,
    #[serde(default)]
    pub extra_supplement: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub path: String,
    pub code: &'static str,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub version: &'static str,
    pub errors: Vec<Issue>,
    pub warnings: Vec<Issue>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Output {
    pub version: &'static str,
    pub learning: String,
    pub supplement: Option<String>,
}

fn issue(path: impl Into<String>, code: &'static str) -> Issue {
    Issue {
        path: path.into(),
        code,
    }
}

/// DB는 항상 최신 저장소이므로 편집기는 항상 교환 버전 2.0으로 쓴다(2026-11-27 결정).
pub const VERSION: &str = "2.0";

fn text_issue(value: &str, limit: usize) -> Option<&'static str> {
    if is_unanswered(value) {
        Some("required")
    } else if value.len() > limit {
        Some("too_long")
    } else {
        None
    }
}

/// `validation::is_valid_answer`와 같은 조건을 사유별로 나눈다.
fn answer_issue(value: &str) -> Option<&'static str> {
    if is_unanswered(value) {
        return Some("required");
    }
    if value.len() > 4096 {
        return Some("too_long");
    }
    if value
        .chars()
        .any(|c| matches!(c, '\n' | '\r' | '\u{0085}' | '\u{2028}' | '\u{2029}'))
    {
        return Some("line_break");
    }
    if value.chars().next().is_some_and(is_white_space)
        || value.chars().last().is_some_and(is_white_space)
    {
        return Some("edge_whitespace");
    }
    if value
        .split(is_white_space)
        .filter(|word| !word.is_empty())
        .count()
        > 4
    {
        return Some("too_many_words");
    }
    None
}

fn supplement_issues(path: &str, payload: &Map<String, Value>, errors: &mut Vec<Issue>) {
    for key in ["explanation", "example", "caution", "category"] {
        if payload.get(key).is_some_and(|v| !v.is_string()) {
            errors.push(issue(format!("{path}.supplement.{key}"), "invalid_type"));
        }
    }
    for key in ["tags", "sources"] {
        if payload
            .get(key)
            .is_some_and(|v| !v.as_array().is_some_and(|a| a.iter().all(Value::is_string)))
        {
            errors.push(issue(format!("{path}.supplement.{key}"), "invalid_type"));
        }
    }
    if payload.get("source_refs").is_some_and(|refs| {
        !refs.as_array().is_some_and(|refs| {
            refs.iter().all(|r| {
                r.get("dataset_id").is_some_and(Value::is_string)
                    && r.get("item_id").is_some_and(Value::is_string)
            })
        })
    }) {
        errors.push(issue(format!("{path}.supplement.source_refs"), "invalid_type"));
    }
}

/// 2.0에 없는 필드(1.0 파일의 미사용 필드)는 저장할 때 빠진다. 원본은 백업에 남는다.
fn extra_issue(path: String, extra: &Map<String, Value>, warnings: &mut Vec<Issue>) {
    if !extra.is_empty() {
        warnings.push(issue(path, "dropped_field"));
    }
}

/// 모든 오류를 필드 경로로 모은다. 오류가 없으면 생성한 JSON을 기존 파서로 다시 확인한다.
pub fn validate(draft: &Draft) -> Report {
    let (mut errors, mut warnings) = (Vec::new(), Vec::new());
    if !is_valid_id(&draft.dataset_id) {
        errors.push(issue("dataset_id", "invalid_id"));
    }
    if let Some(code) = text_issue(&draft.title, 4096) {
        errors.push(issue("title", code));
    }
    if draft.items.is_empty() {
        errors.push(issue("items", "required"));
    } else if draft.items.len() > MAX_ITEMS {
        errors.push(issue("items", "too_many"));
    }
    let mut seen = HashSet::new();
    for (index, item) in draft.items.iter().enumerate() {
        let path = format!("items[{index}]");
        if !is_valid_id(&item.id) {
            errors.push(issue(format!("{path}.id"), "invalid_id"));
        } else if !seen.insert(item.id.as_str()) {
            errors.push(issue(format!("{path}.id"), "duplicate_id"));
        }
        if let Some(code) = text_issue(&item.question, 16_384) {
            errors.push(issue(format!("{path}.question"), code));
        }
        match &item.criteria {
            Criteria::ShortAnswer {
                answer,
                accepted_answers,
            } => {
                if let Some(code) = answer_issue(answer) {
                    errors.push(issue(format!("{path}.answer"), code));
                }
                if accepted_answers.len() > 64 {
                    errors.push(issue(format!("{path}.accepted_answers"), "too_many"));
                }
                for (k, alias) in accepted_answers.iter().enumerate() {
                    if let Some(code) = answer_issue(alias) {
                        errors.push(issue(format!("{path}.accepted_answers[{k}]"), code));
                    }
                }
            }
            Criteria::Descriptive {
                reference_answer,
                key_points,
            } => {
                if let Some(code) = text_issue(reference_answer, 65_536) {
                    errors.push(issue(format!("{path}.reference_answer"), code));
                }
                if key_points.is_empty() {
                    errors.push(issue(format!("{path}.key_points"), "required"));
                } else if key_points.len() > 64 {
                    errors.push(issue(format!("{path}.key_points"), "too_many"));
                }
                for (k, point) in key_points.iter().enumerate() {
                    if let Some(code) = text_issue(point, 8192) {
                        errors.push(issue(format!("{path}.key_points[{k}]"), code));
                    }
                }
            }
        }
        supplement_issues(&path, &item.supplement, &mut errors);
        extra_issue(format!("{path}.extra"), &item.extra, &mut warnings);
    }
    if draft
        .dataset_metadata
        .as_ref()
        .is_some_and(|v| !v.is_object())
    {
        errors.push(issue("dataset_metadata", "invalid_type"));
    }
    extra_issue("extra_learning".into(), &draft.extra_learning, &mut warnings);
    extra_issue("extra_supplement".into(), &draft.extra_supplement, &mut warnings);
    if draft.learning_links.len() > MAX_ITEMS {
        errors.push(issue("learning_links", "too_many"));
    }
    let ids: HashSet<&str> = draft.items.iter().map(|i| i.id.as_str()).collect();
    for (k, link) in draft.learning_links.iter().enumerate() {
        let path = format!("learning_links[{k}]");
        if !is_valid_id(&link.item_id) {
            errors.push(issue(format!("{path}.item_id"), "invalid_id"));
        }
        if link.prerequisites.len() > 64 {
            errors.push(issue(format!("{path}.prerequisites"), "too_many"));
        }
        // 출발 문항이 목록에 없는 연결은 보존만 하므로 형식만 본다.
        let editable = ids.contains(link.item_id.as_str());
        for (j, target) in link.prerequisites.iter().enumerate() {
            let target_path = format!("{path}.prerequisites[{j}]");
            if !is_valid_id(&target.dataset_id) || !is_valid_id(&target.item_id) {
                errors.push(issue(target_path, "invalid_id"));
            } else if editable && target.dataset_id == draft.dataset_id {
                if target.item_id == link.item_id {
                    errors.push(issue(target_path, "self_reference"));
                } else if !ids.contains(target.item_id.as_str()) {
                    errors.push(issue(target_path, "missing_target"));
                }
            }
        }
    }
    if errors.is_empty() {
        let checked = build(draft).and_then(|out| {
            learning_format::parse_package(
                out.learning.as_bytes(),
                out.supplement.as_deref().map(str::as_bytes),
            )
            .map(|_| ())
        });
        if let Err(error) = checked {
            errors.push(issue(
                error.field_path.unwrap_or_else(|| "learning".into()),
                "format",
            ));
        }
    }
    Report {
        version: VERSION,
        errors,
        warnings,
    }
}

#[derive(Serialize)]
struct OutLearning<'a> {
    schema_version: &'static str,
    dataset_id: &'a str,
    title: &'a str,
    items: Vec<OutItem<'a>>,
}
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum OutItem<'a> {
    ShortAnswer {
        id: &'a str,
        question: &'a str,
        answer: &'a str,
        accepted_answers: &'a [String],
    },
    Descriptive {
        id: &'a str,
        question: &'a str,
        reference_answer: &'a str,
        key_points: &'a [String],
    },
}
#[derive(Serialize)]
struct OutSupplementItem<'a> {
    id: &'a str,
    #[serde(flatten)]
    payload: &'a Map<String, Value>,
}
#[derive(Serialize)]
struct OutLink<'a> {
    item_id: &'a str,
    prerequisites: &'a [learning_format::ItemKey],
    #[serde(skip_serializing_if = "Option::is_none")]
    stage: &'a Option<Stage>,
}
#[derive(Serialize)]
struct OutSupplement<'a> {
    schema_version: &'static str,
    dataset_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    dataset_metadata: &'a Option<Value>,
    items: Vec<OutSupplementItem<'a>>,
    learning_links: Vec<OutLink<'a>>,
}

fn pretty(value: &impl Serialize) -> AppResult<String> {
    let mut text = serde_json::to_string_pretty(value).map_err(|_| AppError::inconsistent())?;
    text.push('\n');
    Ok(text)
}

/// 앱 형식(교환 2.0·UTF-8·2칸 들여쓰기·LF)으로 쓴다. 문자열 값은 바꾸지 않는다.
/// 보충 항목은 내용이 있거나 시작 근거에 항목이 있던 문항만 쓴다(부재 보존·명시적 비움 구분).
/// 2.0에 없는 미사용 필드(`extra`)는 쓰지 않는다.
pub fn build(draft: &Draft) -> AppResult<Output> {
    let items: Vec<OutItem> = draft
        .items
        .iter()
        .map(|item| match &item.criteria {
            Criteria::ShortAnswer {
                answer,
                accepted_answers,
            } => OutItem::ShortAnswer {
                id: &item.id,
                question: &item.question,
                answer,
                accepted_answers,
            },
            Criteria::Descriptive {
                reference_answer,
                key_points,
            } => OutItem::Descriptive {
                id: &item.id,
                question: &item.question,
                reference_answer,
                key_points,
            },
        })
        .collect();
    let learning = pretty(&OutLearning {
        schema_version: VERSION,
        dataset_id: &draft.dataset_id,
        title: &draft.title,
        items,
    })?;
    let entries: Vec<OutSupplementItem> = draft
        .items
        .iter()
        .filter(|item| !item.supplement.is_empty() || item.had_supplement)
        .map(|item| OutSupplementItem {
            id: &item.id,
            payload: &item.supplement,
        })
        .collect();
    // 2.0 보충 파일은 연결 전체를 교체하므로 항상 쓴다(마지막 연결 삭제도 전달).
    let supplement = pretty(&OutSupplement {
        schema_version: VERSION,
        dataset_id: &draft.dataset_id,
        dataset_metadata: &draft.dataset_metadata,
        items: entries,
        learning_links: draft
            .learning_links
            .iter()
            .map(|link| OutLink {
                item_id: &link.item_id,
                prerequisites: &link.prerequisites,
                stage: &link.stage,
            })
            .collect(),
    })?;
    Ok(Output {
        version: VERSION,
        learning,
        supplement: Some(supplement),
    })
}

fn unreadable(path: impl Into<String>) -> AppError {
    AppError {
        code: "ValidationError",
        message: "편집기로 읽을 수 없는 자료 형식이에요. 안내된 위치를 고쳐 다시 시도해주세요.".into(),
        field_path: Some(path.into()),
        retryable: false,
    }
}
fn text_field(object: &Map<String, Value>, key: &str, path: &str) -> AppResult<String> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(text)) => Ok(text.clone()),
        Some(_) => Err(unreadable(path)),
    }
}
fn text_list(object: &Map<String, Value>, key: &str, path: &str) -> AppResult<Vec<String>> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(values)) => values
            .iter()
            .enumerate()
            .map(|(k, v)| {
                v.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| unreadable(format!("{path}[{k}]")))
            })
            .collect(),
        Some(_) => Err(unreadable(path)),
    }
}
fn rest(object: &Map<String, Value>, known: &[&str]) -> Map<String, Value> {
    object
        .iter()
        .filter(|(k, _)| !known.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}
fn parse_object(text: &str, path: &str) -> AppResult<Map<String, Value>> {
    if text.len() > MAX_JSON_BYTES {
        return Err(AppError::new(
            "ValidationError",
            "자료는 각각 16 MiB 이하로 준비해주세요.",
            false,
        ));
    }
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(object)) => Ok(object),
        _ => Err(unreadable(path)),
    }
}

/// 파일·붙여넣기를 편집 초안으로 읽는다. 내용 오류(빈 값·4단어 초과 등)는 거부하지 않고
/// `validate`가 보여 주게 하며, 초안으로 표현할 수 없는 구조만 거부한다.
pub fn read_package(learning: &str, supplement: Option<&str>) -> AppResult<Draft> {
    let object = parse_object(learning, "learning")?;
    let version = match object.get("schema_version").and_then(Value::as_str) {
        Some(v @ ("1.0" | "2.0")) => v.to_owned(),
        _ => {
            return Err(AppError::new(
                "UnsupportedFormat",
                "지원하는 자료 버전은 1.0과 2.0이에요.",
                false,
            ))
        }
    };
    let Some(raw_items) = object.get("items").and_then(Value::as_array) else {
        return Err(unreadable("items"));
    };
    if raw_items.len() > MAX_ITEMS {
        return Err(unreadable("items"));
    }
    let mut items = Vec::with_capacity(raw_items.len());
    for (index, raw) in raw_items.iter().enumerate() {
        let path = format!("items[{index}]");
        let item = raw.as_object().ok_or_else(|| unreadable(&path))?;
        let kind = if version == "2.0" {
            match item.get("type").and_then(Value::as_str) {
                Some(kind @ ("short_answer" | "descriptive")) => kind,
                _ => return Err(unreadable(format!("{path}.type"))),
            }
        } else {
            if ["type", "reference_answer", "key_points"]
                .iter()
                .any(|key| item.contains_key(*key))
            {
                return Err(unreadable(format!("{path}.type")));
            }
            "short_answer"
        };
        let id = text_field(item, "id", &format!("{path}.id"))?;
        let question = text_field(item, "question", &format!("{path}.question"))?;
        let (criteria, known): (Criteria, &[&str]) = if kind == "short_answer" {
            (
                Criteria::ShortAnswer {
                    answer: text_field(item, "answer", &format!("{path}.answer"))?,
                    accepted_answers: text_list(
                        item,
                        "accepted_answers",
                        &format!("{path}.accepted_answers"),
                    )?,
                },
                &["type", "id", "question", "answer", "accepted_answers"],
            )
        } else {
            (
                Criteria::Descriptive {
                    reference_answer: text_field(
                        item,
                        "reference_answer",
                        &format!("{path}.reference_answer"),
                    )?,
                    key_points: text_list(item, "key_points", &format!("{path}.key_points"))?,
                },
                &["type", "id", "question", "reference_answer", "key_points"],
            )
        };
        items.push(DraftItem {
            id,
            question,
            criteria,
            supplement: Map::new(),
            had_supplement: false,
            extra: rest(item, known),
        });
    }
    let mut draft = Draft {
        base_version: Some(version.clone()),
        dataset_id: text_field(&object, "dataset_id", "dataset_id")?,
        title: text_field(&object, "title", "title")?,
        items,
        dataset_metadata: None,
        learning_links: Vec::new(),
        extra_learning: rest(&object, &["schema_version", "dataset_id", "title", "items"]),
        extra_supplement: Map::new(),
    };
    if let Some(text) = supplement {
        let object = parse_object(text, "supplement")?;
        if object.get("schema_version").and_then(Value::as_str) != Some(version.as_str()) {
            return Err(unreadable("supplement.schema_version"));
        }
        if object.get("dataset_id").and_then(Value::as_str) != Some(draft.dataset_id.as_str()) {
            return Err(unreadable("supplement.dataset_id"));
        }
        draft.dataset_metadata = object.get("dataset_metadata").filter(|v| !v.is_null()).cloned();
        let positions: HashMap<String, usize> = draft
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| (item.id.clone(), i))
            .collect();
        let raw = match object.get("items") {
            None | Some(Value::Null) => &[][..],
            Some(Value::Array(values)) => values.as_slice(),
            Some(_) => return Err(unreadable("supplement.items")),
        };
        let mut seen = HashSet::new();
        for (k, entry) in raw.iter().enumerate() {
            let path = format!("supplement.items[{k}].id");
            let entry = entry.as_object().ok_or_else(|| unreadable(&path))?;
            let id = entry.get("id").and_then(Value::as_str).ok_or_else(|| unreadable(&path))?;
            let index = *positions.get(id).ok_or_else(|| unreadable(&path))?;
            if !seen.insert(id.to_owned()) {
                return Err(unreadable(&path));
            }
            draft.items[index].supplement = rest(entry, &["id"]);
            draft.items[index].had_supplement = true;
        }
        match object.get("learning_links") {
            None | Some(Value::Null) => {}
            Some(_) if version == "1.0" => return Err(unreadable("supplement.learning_links")),
            Some(links) => {
                draft.learning_links = serde_json::from_value(links.clone())
                    .map_err(|_| unreadable("supplement.learning_links"))?;
            }
        }
        draft.extra_supplement = rest(
            &object,
            &[
                "schema_version",
                "dataset_id",
                "dataset_metadata",
                "items",
                "learning_links",
            ],
        );
    }
    Ok(draft)
}

/// 화면에서 ID를 고칠 수 없으므로, 형식이 틀리거나 겹치는 ID는 앱이 새로 만든다.
/// 이런 ID는 가져오기를 통과할 수 없어 앱에 등록된 적이 없으므로 기존 기록과 섞이지 않는다.
/// 같은 자료 안의 연결은 새 ID로 옮긴다. 바꾼 개수를 돌려준다.
#[cfg(test)]
pub fn repair_ids(draft: &mut Draft) -> usize {
    let mut repaired = 0;
    if !is_valid_id(&draft.dataset_id) {
        let old = std::mem::replace(&mut draft.dataset_id, format!("d-{}", uuid::Uuid::new_v4()));
        for link in &mut draft.learning_links {
            for target in &mut link.prerequisites {
                if target.dataset_id == old {
                    target.dataset_id = draft.dataset_id.clone();
                }
            }
        }
        repaired += 1;
    }
    let mut seen = HashSet::new();
    for index in 0..draft.items.len() {
        let id = draft.items[index].id.clone();
        if is_valid_id(&id) && seen.insert(id.clone()) {
            continue;
        }
        let fresh = format!("q-{}", uuid::Uuid::new_v4());
        seen.insert(fresh.clone());
        draft.items[index].id = fresh.clone();
        for link in &mut draft.learning_links {
            if link.item_id == id {
                link.item_id = fresh.clone();
            }
            for target in &mut link.prerequisites {
                if target.dataset_id == draft.dataset_id && target.item_id == id {
                    target.item_id = fresh.clone();
                }
            }
        }
        repaired += 1;
    }
    repaired
}

/// DB에 등록된 묶음 전체에서 시작하는 초안. 보충 행이 있는 활성 문항만 `had_supplement`.
#[cfg(test)]
pub fn draft_from_export(dataset_id: &str, db_version: u8, export: crate::transfer::DatasetExport) -> Draft {
    let crate::transfer::DatasetExport {
        title,
        metadata,
        items,
        mut supplements,
        links,
    } = export;
    Draft {
        base_version: Some(if db_version == 1 { "1.0" } else { "2.0" }.into()),
        dataset_id: dataset_id.into(),
        title,
        items: items
            .into_iter()
            .map(|(id, question, criteria)| {
                let payload = supplements.remove(&id);
                DraftItem {
                    had_supplement: payload.is_some(),
                    supplement: match payload {
                        Some(Value::Object(map)) => map,
                        _ => Map::new(),
                    },
                    id,
                    question,
                    criteria,
                    extra: Map::new(),
                }
            })
            .collect(),
        dataset_metadata: metadata,
        learning_links: links,
        extra_learning: Map::new(),
        extra_supplement: Map::new(),
    }
}
