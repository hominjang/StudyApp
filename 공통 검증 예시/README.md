# 공통 검증 예시

Windows(Rust)와 Android(Kotlin)가 **같은 가상 예시 파일을 읽어 같은 결과를 내는지** 자동 테스트로 확인한다. 기준과 이유는 [Android 공통 규칙 대응](../Android/구현설계/02_공통규칙대응.md#공통-검증-예시), 형식을 정한 단계는 [Android 구현 진행 계획](../Android/작업계획/04_구현진행계획.md#1단계-공통-검증-예시-형식)에 있다.

모든 값은 가상 값이다. 실제 문항·정답·답변·기록은 넣지 않는다. [데이터와 Git 관리](<../공통 개발 문서/개발원칙/01_실제데이터와Git관리.md>)

## 묶음

| 폴더·파일 | 규칙 | Windows 함수 | 공통 문서 |
| --- | --- | --- | --- |
| `id/basic.json` | 자료·문항 ID 형식 | `validation::is_valid_id` | [식별과 관계](<../공통 개발 문서/상세설계/데이터/03_식별과관계.md>) |
| `whitespace/unanswered.json` | 공백 25자와 미응답 판정 | `validation::is_unanswered` | [자동 채점 기준](<../공통 개발 문서/상세설계/학습규칙/02_1_자동채점기준.md>) |
| `answer-format/basic.json` | 단답형 정답 표기 형식 | `validation::is_valid_answer` | [학습 데이터](<../공통 개발 문서/상세설계/데이터/01_학습데이터.md>) |
| `grading/exact-v1.json` | 단답형 완전 일치 채점 | `exam::grade` | [자동 채점 기준](<../공통 개발 문서/상세설계/학습규칙/02_1_자동채점기준.md>) |
| `learning-v2/parse.json` | 2.0 학습 파일 해석·검증 | `learning_format::parse_learning` | [교환 형식 2.0](<../공통 개발 문서/상세설계/데이터/06_확장자료교환형식.md>) |
| `learning-v2/import-decode.json` | 가져오기 파일의 크기·UTF-8·BOM 처리 | `import_file::read_selected` | 같은 문서 |

`learning-v2/parse.json`은 2.0 형식만 다룬다. Windows 해석기가 읽는 1.0 형식은 Android 1차 범위가 아니다. BOM은 가져오기 파일 읽기에서만 떼어 내고, 해석 단계에 BOM이 남아 있으면 거부한다(Windows 동작).

## 파일 형식

UTF-8(BOM 없음) JSON 하나에 규칙 하나를 둔다.

```json
{
  "format": "studyapp-fixture-1",
  "rule": "grading/exact-v1",
  "description": "예시 묶음 설명",
  "cases": [
    { "name": "사례 이름", "input": { }, "expected": { "ok": "값" } }
  ]
}
```

| 필드 | 뜻 |
| --- | --- |
| `format` | 형식 버전. 바꾸면 두 플랫폼 테스트를 함께 고친다 |
| `rule` | 규칙 이름. 폴더 이름(과 파일 이름)으로 정한다 |
| `cases[].input` | 규칙 함수의 입력. 이름은 Windows 함수 인자와 같게 쓴다 |
| `cases[].input.text` | 바이트 입력을 문자열로 줄 때. UTF-8로 바꿔 넣는다 |
| `cases[].input.bytes_hex` | BOM·잘못된 UTF-8처럼 문자열로 쓸 수 없는 바이트 입력. 16진수 문자열 |
| `cases[].input.pad_to_bytes` | 입력 뒤를 공백(0x20)으로 채워 이 바이트 수로 맞춘다. 크기 상한 경계용 |
| `cases[].random_calls` | 섞기 함수가 불릴 때마다 적용할 순열 목록(출제 규칙에서 사용 예정) |
| `cases[].expected` | 성공은 `{"ok": 값}`, 실패는 `{"error": {"code": "...", "field_path": "..." 또는 null}}`. 안내 문구는 비교하지 않는다 |

공백·제어 문자처럼 눈에 보이지 않는 문자는 `\u3000`처럼 JSON 이스케이프로 쓴다.

## 실행

| 플랫폼 | 테스트 | 실행 |
| --- | --- | --- |
| Windows | `Window/src-tauri/src/common_fixtures.rs`, `import_file.rs`의 테스트 | `Window`에서 `cargo test --manifest-path ./src-tauri/Cargo.toml --lib --offline` |
| Android | `core`의 JVM 테스트(구현 3단계에서 추가) | Gradle 테스트 |

예시 폴더를 찾지 못하거나 사례가 비어 있으면 테스트는 실패한다.

## 갱신

- 공통 규칙이 바뀌면 공통 문서·예시·두 플랫폼 테스트를 같은 작업에서 고친다. 한쪽 테스트만 실패하는 상태로 끝내지 않는다.
- 새 사례를 넣었는데 Windows 결과가 공통 문서와 다르면, 어느 쪽이 맞는지 공통 문서를 기준으로 판단해 [Android 작업 결과](../Android/작업계획/06_개발환경과공통검증예시.md)에 기록한다.
- 출제·평가·오답 대상 등 나머지 묶음은 Android 구현 3단계에서 해당 규칙을 만들기 직전에 추가한다.
