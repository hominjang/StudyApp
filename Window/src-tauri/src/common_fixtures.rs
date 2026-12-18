//! 저장소 루트의 `공통 검증 예시/`를 읽어 Windows 결과와 비교한다. 테스트 전용이며
//! Android(Kotlin) 테스트가 같은 파일을 읽는다. 형식은 예시 폴더의 README를 따른다.
use crate::{
    error::AppError,
    exam::grade,
    learning_format::parse_learning,
    validation::{is_unanswered, is_valid_answer, is_valid_id},
};
use serde_json::{json, Value};
use std::path::PathBuf;

pub(crate) struct Case {
    pub name: String,
    pub input: Value,
    pub expected: Value,
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../공통 검증 예시")
}

/// 예시 파일을 읽는다. 파일이 없거나 형식·규칙 이름이 다르거나 사례가 비면 실패한다.
pub(crate) fn load(relative: &str, rule: &str) -> Vec<Case> {
    let path = root().join(relative);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["format"], "studyapp-fixture-1", "{relative}");
    assert_eq!(file["rule"], rule, "{relative}");
    let cases = file["cases"].as_array().expect("cases");
    assert!(!cases.is_empty(), "{relative}");
    cases
        .iter()
        .map(|case| Case {
            name: case["name"].as_str().expect("name").to_owned(),
            input: case["input"].clone(),
            expected: case["expected"].clone(),
        })
        .collect()
}

/// `text` 또는 `bytes_hex` 입력을 바이트로 만들고 `pad_to_bytes`까지 공백으로 채운다.
pub(crate) fn input_bytes(input: &Value) -> Vec<u8> {
    let mut bytes = match input.get("bytes_hex").and_then(Value::as_str) {
        Some(hex) => (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect(),
        None => input["text"].as_str().expect("text").as_bytes().to_vec(),
    };
    if let Some(size) = input.get("pad_to_bytes").and_then(Value::as_u64) {
        assert!(bytes.len() <= size as usize);
        bytes.resize(size as usize, b' ');
    }
    bytes
}

pub(crate) fn error_value(error: &AppError) -> Value {
    json!({ "error": { "code": error.code, "field_path": error.field_path } })
}

/// 모든 사례를 실행하고 어긋난 사례를 한꺼번에 보고한다.
pub(crate) fn check(relative: &str, rule: &str, mut run: impl FnMut(&Value) -> Value) {
    let failures: Vec<String> = load(relative, rule)
        .into_iter()
        .filter_map(|case| {
            let actual = run(&case.input);
            (actual != case.expected).then(|| {
                format!("{relative} / {}: expected {} but got {actual}", case.name, case.expected)
            })
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

fn text<'a>(input: &'a Value, key: &str) -> &'a str {
    input[key].as_str().unwrap_or_else(|| panic!("{key}"))
}

#[test]
fn id_matches_common_fixtures() {
    check("id/basic.json", "id", |input| json!({ "ok": is_valid_id(text(input, "value")) }));
}

#[test]
fn whitespace_matches_common_fixtures() {
    check("whitespace/unanswered.json", "whitespace", |input| {
        json!({ "ok": is_unanswered(text(input, "value")) })
    });
}

#[test]
fn answer_format_matches_common_fixtures() {
    check("answer-format/basic.json", "answer-format", |input| {
        json!({ "ok": is_valid_answer(text(input, "value")) })
    });
}

#[test]
fn grading_matches_common_fixtures() {
    check("grading/exact-v1.json", "grading/exact-v1", |input| {
        let aliases: Vec<String> = serde_json::from_value(input["accepted_answers"].clone()).unwrap();
        let (judgement, reason) = grade(text(input, "response"), text(input, "answer"), &aliases);
        json!({ "ok": { "judgement": judgement, "reason": reason } })
    });
}

#[test]
fn learning_v2_parse_matches_common_fixtures() {
    check("learning-v2/parse.json", "learning-v2/parse", |input| {
        match parse_learning(&input_bytes(input)) {
            Ok(learning) => json!({ "ok": {
                "dataset_id": learning.dataset_id,
                "item_count": learning.items.len(),
            } }),
            Err(error) => error_value(&error),
        }
    });
}
