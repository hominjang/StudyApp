/** 공통 문서 07_AI문항생성프롬프트.md의 프롬프트와 같아야 한다(화면 검사가 확인). */
export const AI_PROMPT = `아래 [원문]으로 학습용 질문–답 자료를 만들어 줘. 결과는 JSON 초안이며 사람이 검토한 뒤 사용한다.

[출력]
세 부분을 이 순서로, 각각 따로 출력한다. 설명 문장은 쓰지 않는다.
1. learning.json — JSON 코드 블록 하나
2. supplement.json — JSON 코드 블록 하나
3. 보류 목록 — 문항으로 만들지 않은 원문 내용과 그 이유를 한 줄씩. 없으면 "없음"

[learning.json 형식]
{"schema_version":"2.0","dataset_id":"자료-id","title":"자료 이름","items":[문항, ...]}
- 단답형 문항: {"type":"short_answer","id":"q-001","question":"질문","answer":"대표 정답","accepted_answers":["다른 정답 표기"]}
- 서술형 문항: {"type":"descriptive","id":"q-002","question":"질문","reference_answer":"참고 답안","key_points":["확인할 핵심 내용", ...]}

[supplement.json 형식]
{"schema_version":"2.0","dataset_id":"learning.json과 같은 값","items":[{"id":"q-001","explanation":"해설","example":"예시","caution":"주의점","category":"분류","tags":["태그"]}],"learning_links":[{"item_id":"q-005","prerequisites":[{"dataset_id":"같은 자료-id","item_id":"q-001"}],"stage":"understanding"}]}
- 보충 항목의 필드는 모두 선택이다. 내용이 없으면 그 필드를 쓰지 않는다.
- learning_links는 어떤 문항을 풀기 전에 먼저 알아야 할 기초 문항을 가리킨다. stage는 foundation, understanding, application 중 하나다. 연결이 없으면 빈 배열로 둔다.

[ID 규칙]
- dataset_id와 문항 id는 소문자 영문·숫자와 사이의 하이픈만 쓰고 1~64자다. 하이픈으로 시작하거나 끝나지 않고 연속하지 않는다.
- 문항 id는 q-001, q-002처럼 자료 안에서 겹치지 않게 붙인다.

[단답형 규칙]
- 정답이 하나로 좁혀지는 질문만 단답형으로 만든다. 필요한 조건과 답의 표기 형식을 질문에 넣는다.
- 대표 정답과 각 허용 표기는 4단어 이하다. 앞뒤 공백과 줄바꿈을 넣지 않는다.
- 채점은 문자열 완전 일치다. 같은 뜻의 다른 표기(약어, 영문/한글 표기 등)는 accepted_answers에 넣는다. 서로 다른 개념은 허용 표기로 묶지 않는다.

[서술형 규칙]
- 정의·이유·차이·종류처럼 설명이 필요한 내용은 서술형으로 만든다.
- reference_answer는 원문에 근거한 모범 답안이다. 4단어 제한이 없다.
- key_points는 답안에서 확인할 핵심 내용 1~5개다.

[내용 규칙]
- 원문에 없는 사실을 만들지 않는다. 근거가 불분명하거나 원문끼리 모순되면 문항으로 만들지 않고 보류 목록에 쓴다.
- 질문에 정답이나 허용 표기를 그대로 넣지 않는다.
- 한 문항은 하나의 개념만 묻는다.
- 질문에 처음 보는 용어나 약어가 나오면, 그 용어의 정의를 묻는 기초 문항을 따로 만들고 learning_links로 연결한다. 기초 문항의 질문에도 또 다른 생소한 용어가 들어가지 않게 한다.
- 약어는 어느 분야의 무엇인지 알 수 있게 질문에 맥락을 넣는다.
- 같은 내용을 묻는 문항을 중복해서 만들지 않는다.

[원문]
`;
