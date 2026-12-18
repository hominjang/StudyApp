import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { runInNewContext } from 'node:vm';
import { build } from 'vite';
import react from '@vitejs/plugin-react';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';

// 직접 만든 가상 초안만 사용한다. 브라우저·DB·파일을 열지 않는다.
async function load(relative, overrides = {}) {
  const entry = fileURLToPath(new URL(`../src/${relative}`, import.meta.url));
  const output = await build({ configFile: false, plugins: [react()], logLevel: 'silent', build: {
    write: false, minify: false, lib: { entry, formats: ['cjs'] },
    rollupOptions: { external: ['react', 'react/jsx-runtime', '@tauri-apps/api/core'], output: { codeSplitting: false } },
  } });
  const compiled = (Array.isArray(output) ? output : [output]).flatMap((bundle) => bundle.output).find((item) => item.type === 'chunk').code;
  const module = { exports: {} };
  const require = createRequire(import.meta.url);
  runInNewContext(compiled, { module, exports: module.exports, require: name => overrides[name] ?? require(name), crypto: globalThis.crypto,
    setTimeout: () => 0, clearTimeout() {} });
  return module.exports;
}
const draft = await load('features/authoring/draft.ts');
const { AI_PROMPT } = await load('features/authoring/aiPrompt.ts');
const { DraftEditor } = await load('features/authoring/DraftEditor.tsx');
const { AuthoringWorkspace } = await load('features/authoring/AuthoringWorkspace.tsx');
const { AuthoringStart, AuthoringActions } = await load('features/authoring/AuthoringStart.tsx');
const { AiPromptWorkspace } = await load('features/authoring/AiPromptWorkspace.tsx');
const { DeleteWorkspace,DeleteConfirmation } = await load('features/authoring/DeleteWorkspace.tsx');
const { ImportReview } = await load('features/authoring/ImportReview.tsx');
const { MaterialWelcome } = await load('features/authoring/MaterialWelcome.tsx');
const { App } = await load('App.tsx');

// vm 컨텍스트의 객체는 프로토타입이 달라 JSON으로 맞춰 비교한다.
const plain = (value) => JSON.parse(JSON.stringify(value));
const short = (id, answer = 'alpha') => ({ id, question: `Synthetic ${id}`, criteria: { type: 'short_answer', answer, accepted_answers: [] }, supplement: {}, had_supplement: false, extra: {} });
const sample = () => ({ base_version: '2.0', dataset_id: 'synthetic', title: 'Synthetic', items: [short('a'), short('b')], dataset_metadata: null,
  learning_links: [{ item_id: 'a', prerequisites: [{ dataset_id: 'synthetic', item_id: 'b' }], stage: null }, { item_id: 'inactive', prerequisites: [{ dataset_id: 'synthetic', item_id: 'a' }] }],
  extra_learning: {}, extra_supplement: {} });

test('앱의 AI 프롬프트는 공통 문서의 프롬프트와 같다', () => {
  const doc = readFileSync(new URL('../../공통 개발 문서/상세설계/데이터/07_AI문항생성프롬프트.md', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  const block = doc.match(/## 프롬프트\n[\s\S]*?```text\n([\s\S]*?)```/)?.[1];
  assert.ok(block); assert.equal(AI_PROMPT, block);
  for (const rule of ['4단어 이하', '보류 목록', 'learning_links', '원문에 없는 사실']) assert.ok(AI_PROMPT.includes(rule));
});

test('새 문항·자료 ID는 앱이 q-/d- + 소문자 UUID v4로 만든다', () => {
  const ids = new Set(Array.from({ length: 50 }, () => draft.newItemId()));
  assert.equal(ids.size, 50);
  for (const id of ids) assert.match(id, /^q-[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  const fresh = draft.emptyDraft();
  assert.match(fresh.dataset_id, /^d-[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  assert.notEqual(fresh.dataset_id, draft.emptyDraft().dataset_id);
  assert.equal(draft.droppedFields({ ...sample(), extra_learning: { a: 1 }, items: [{ ...short('a'), extra: { b: 1, c: 2 } }] }), 3);
});

test('저장된 문항의 유형 변경은 새 ID로 바꾸고 연결도 옮긴다', () => {
  const before = sample();
  const changed = draft.changeType(before, 1, 'descriptive', new Set(['a', 'b']));
  const item = changed.items[1];
  assert.notEqual(item.id, 'b'); assert.equal(item.criteria.type, 'descriptive'); assert.equal(item.question, 'Synthetic b');
  assert.deepEqual(plain(changed.learning_links[0].prerequisites), [{ dataset_id: 'synthetic', item_id: item.id }]);
  const fresh = draft.changeType(before, 1, 'descriptive', new Set());
  assert.equal(fresh.items[1].id, 'b');
});

test('문항 삭제는 그 문항에서 출발하는 연결만 지우고 비활성 연결은 보존한다', () => {
  const removed = draft.removeItem(sample(), 0);
  assert.deepEqual(plain(removed.items.map((i) => i.id)), ['b']);
  assert.deepEqual(plain(removed.learning_links.map((l) => l.item_id)), ['inactive']);
  assert.equal(draft.preservedLinks(removed), 1);
  const cleared = draft.setLink(sample(), 'a', [], null);
  assert.deepEqual(plain(cleared.learning_links.map((l) => l.item_id)), ['inactive']);
  const added = draft.setLink({ ...sample(), learning_links: [] }, 'b', [{ dataset_id: 'other', item_id: 'x' }], 'foundation');
  assert.deepEqual(plain(added.learning_links), [{ item_id: 'b', prerequisites: [{ dataset_id: 'other', item_id: 'x' }], stage: 'foundation' }]);
});

test('보충 필드를 비우면 키를 지우고 다른 보충 필드는 보존한다', () => {
  const item = draft.setSupplementField({ ...short('a'), supplement: { explanation: 'Synthetic', source_refs: [{ dataset_id: 'Raw', item_id: 'Q' }] }, had_supplement: true }, 'explanation', '');
  assert.deepEqual(plain(item.supplement), { source_refs: [{ dataset_id: 'Raw', item_id: 'Q' }] });
  assert.deepEqual(plain(draft.otherSupplementKeys(item)), ['source_refs']);
  assert.equal(draft.describePath(sample(), 'items[1].accepted_answers[0]'), '2번 문항 · 허용 표기 1');
  assert.equal(draft.describePath(sample(), 'learning_links[1].prerequisites[0]'), '보존 중인 기초 연결');
});

test('편집기는 자료명·질문·정답 중심으로 표시하고 ID를 드러내지 않는다', () => {
  const report = { version: '2.0', errors: [{ path: 'items[0].answer', code: 'too_many_words' }], warnings: [] };
  const withOther = { ...sample(), learning_links: [{ item_id: 'a', prerequisites: [{ dataset_id: 'other-set', item_id: 'z' }], stage: null }, ...sample().learning_links] };
  const html = renderToStaticMarkup(createElement(DraftEditor, { draft: withOther, report, persisted: new Set(['a', 'b']), onChange() {} }));
  for (const text of ['자료명', '대표 정답', '허용 표기 추가', '4단어 이하로 줄여주세요.', '보충 정보 (선택)', '기초 연결', '기초 문항 추가', '다른 자료의 문항 (그대로 보존)', '목록에 없는 문항의 기초 연결 1개', '저장된 문항의 유형을 바꾸면 새 문항으로']) assert.ok(html.includes(text), text);
  for (const hidden of ['자료 ID', '문항 ID', 'other-set', 'synthetic', '다른 자료 ID']) assert.ok(!html.includes(hidden), hidden);
  assert.match(html, /aria-invalid="true"/);
});

test('문항 목록과 문제 영역에 변경 태그와 번호 이동 입력을 표시한다', () => {
  const baseline=sample();const changed={...baseline,items:[{...baseline.items[0],question:'Synthetic changed'},...baseline.items.slice(1),short('new')]};
  const html=renderToStaticMarkup(createElement(DraftEditor,{draft:changed,baseline,report:null,persisted:new Set(['a','b']),onChange(){}}));
  assert.equal((html.match(/class="author-change-tag modified"/g)||[]).length,2);
  assert.match(html,/class="author-change-tag added"/);assert.match(html,/이동할 문항 번호/);assert.match(html,/해당 번호로 이동/);
  assert.match(html,/type="number" min="1" max="3" step="1"/);
  const saved=renderToStaticMarkup(createElement(DraftEditor,{draft:changed,baseline:changed,report:null,persisted:new Set(),onChange(){}}));
  assert.doesNotMatch(saved,/class="author-change-tag (added|modified|moved)"/);
});

test('작성·편집 시작 화면과 학습/자료 관리 메뉴 묶음', () => {
  const html = renderToStaticMarkup(createElement(AuthoringWorkspace, { ready: false, datasets: [], onBusy() {}, guardRef: { current: null }, onImported() {} }));
  for (const text of ['기존 자료 편집', '새로 만들기', 'JSON 불러오기', 'JSON 직접 입력']) assert.ok(html.includes(text), text);
  assert.doesNotMatch(html, /<select|<textarea|AI 프롬프트 복사|JSON 사본 내보내기/);
  const nav = renderToStaticMarkup(createElement(App)).match(/<nav aria-label="주 메뉴">([\s\S]*?)<\/nav>/)?.[1];
  assert.ok(nav);
  const names = ['>학습<', '자료 학습', '시험 시작', '시험 기록', '>자료 관리<', '자료 작성·편집', '자료 삭제', 'AI 문항 초안'];
  assert.ok(!nav.includes('자료 추가'));
  for (let i = 1; i < names.length; i++) assert.ok(nav.indexOf(names[i - 1]) < nav.indexOf(names[i]), names[i]);
});

function elements(tree) {
  if (!tree || typeof tree !== 'object') return [];
  if (Array.isArray(tree)) return tree.flatMap(elements);
  return [tree, ...elements(tree.props?.children)];
}
function startProps(overrides = {}) {
  return {view:'choose',datasets:[],disabled:false,paste:{learning:'',supplement:''},
    onExisting(){},onNew(){},onFile(){},onPaste(){},onOpenDataset(){},onPasteChange(){},onReadPaste(){},onBack(){},...overrides};
}
test('자료 없는 시작 안내는 만들기·JSON 불러오기·AI 안내로 연결한다',()=>{
  const calls=[];
  const props={disabled:false,onCreate:()=>calls.push('new'),onOpenFile:()=>calls.push('file'),onAi:()=>calls.push('ai')};
  const html=renderToStaticMarkup(createElement(MaterialWelcome,props));assert.match(html,/아직 학습 자료가 없어요/);assert.match(html,/JSON을 몰라도/);
  const buttons=elements(MaterialWelcome(props)).filter(e=>e.type==='button');assert.equal(buttons.length,3);buttons.forEach(b=>b.props.onClick());assert.deepEqual(calls,['new','file','ai']);
  assert.ok(elements(MaterialWelcome({...props,disabled:true})).filter(e=>e.type==='button').every(b=>b.props.disabled));
  // The initial loading render must not claim a confirmed empty store.
  const loading=renderToStaticMarkup(createElement(App));assert.doesNotMatch(loading,/아직 학습 자료가 없어요/);
});
test('네 가지 시작 항목은 각각의 동작만 호출하며 입력을 미리 펼치지 않는다', () => {
  const calls=[];
  const props=startProps({onExisting:()=>calls.push('existing'),onNew:()=>calls.push('new'),onFile:()=>calls.push('file'),onPaste:()=>calls.push('paste')});
  const tree=AuthoringStart(props);const buttons=elements(tree).filter(e=>e.type==='button');
  assert.equal(buttons.length,4);
  buttons.forEach(b=>b.props.onClick());
  assert.deepEqual(calls,['existing','new','file','paste']);
  assert.equal(elements(tree).filter(e=>['select','input','textarea'].includes(e.type)).length,0);
  const disabled=elements(AuthoringStart({...props,disabled:true})).filter(e=>e.type==='button');
  assert.ok(disabled.every(b=>b.props.disabled));
});
test('기존 자료 화면에서 선택한 자료만 열고 JSON 입력을 함께 표시하지 않는다', () => {
  const opened=[];
  const props=startProps({view:'existing',datasets:[{dataset_id:'synthetic',title:'Synthetic set',question_count:2}],onOpenDataset:id=>opened.push(id)});
  const tree=AuthoringStart(props);const html=renderToStaticMarkup(tree);
  assert.match(html,/Synthetic set/);assert.doesNotMatch(html,/<textarea|학습 JSON|JSON 직접 입력/);
  elements(tree).find(e=>e.type==='button'&&e.props.className==='author-entry').props.onClick();
  assert.deepEqual(opened,['synthetic']);
  assert.match(renderToStaticMarkup(AuthoringStart({...props,datasets:[]})),/편집할 자료가 없어요/);
});
test('JSON 직접 입력은 별도 화면에서 원문을 유지하고 준비되면 편집기로 연다', () => {
  const changes=[];let read=0;
  const props=startProps({view:'paste',paste:{learning:'Synthetic\r\nJSON',supplement:''},onPasteChange:value=>changes.push(plain(value)),onReadPaste:()=>read++});
  const tree=AuthoringStart(props);const areas=elements(tree).filter(e=>e.type==='textarea');
  assert.equal(areas.length,2);assert.equal(areas[0].props.value,'Synthetic\r\nJSON');
  areas[1].props.onChange({target:{value:'Synthetic supplement'}});
  assert.deepEqual(changes,[{learning:'Synthetic\r\nJSON',supplement:'Synthetic supplement'}]);
  const buttons=elements(tree).filter(e=>e.type==='button');buttons[0].props.onClick();assert.equal(read,1);
  assert.ok(elements(AuthoringStart({...props,paste:{learning:'',supplement:''}})).find(e=>e.type==='button').props.disabled);
});
test('편집 하단은 임시 저장·저장 후 학습하기·편집 닫기를 분리하고 처리 중에는 모두 잠긴다', () => {
  const calls=[];const props={canSave:true,busy:false,onSave:()=>calls.push('save'),onSaveAndStudy:()=>calls.push('study'),onClose:()=>calls.push('close')};
  const tree=AuthoringActions(props);const buttons=elements(tree).filter(e=>e.type==='button');
  assert.deepEqual(buttons.map(b=>b.props.children),['임시 저장','저장 후 학습하기','편집 닫기']);
  buttons.forEach(b=>b.props.onClick());assert.deepEqual(calls,['save','study','close']);
  assert.ok(elements(AuthoringActions({...props,busy:true})).filter(e=>e.type==='button').every(b=>b.props.disabled));
  const invalid=elements(AuthoringActions({...props,canSave:false})).filter(e=>e.type==='button');
  assert.ok(invalid[0].props.disabled&&invalid[1].props.disabled&&!invalid[2].props.disabled);
});
test('AI 안내는 별도 화면에서 외부 도구 사용과 초안 검토·복사를 안내한다', () => {
  const html=renderToStaticMarkup(createElement(AiPromptWorkspace));
  for(const text of ['AI로 문항 초안 만들기','AI 프롬프트 복사','외부로 보내지는 않아요','JSON 직접 입력']) assert.ok(html.includes(text),text);
  assert.doesNotMatch(html,/자료 선택|JSON 사본 내보내기/);
});
test('자료 삭제는 대상과 보존 기록을 확인하고 불명확한 결과에서는 같은 요청 확인만 허용한다',()=>{
  const intent={dataset_id:'synthetic',title:'Synthetic set',question_count:2,expected_hash:'a'.repeat(64)};
  const html=renderToStaticMarkup(createElement(DeleteConfirmation,{intent,busy:false,uncertain:false,onConfirm(){},onCancel(){}}));
  assert.match(html,/Synthetic set/);assert.match(html,/2문항/);assert.match(html,/되돌릴 수 없어요/);assert.match(html,/진행 중 시험/);assert.match(html,/그대로 보존/);assert.match(html,/<dialog/);
  const calls=[];const tree=DeleteConfirmation({intent,busy:false,uncertain:true,onConfirm:()=>calls.push('confirm'),onCancel:()=>calls.push('cancel')});
  const buttons=elements(tree).filter(e=>e.type==='button');assert.ok(buttons[0].props.disabled);assert.ok(!buttons[1].props.disabled);buttons[1].props.onClick();assert.deepEqual(calls,['confirm']);
  const empty=renderToStaticMarkup(createElement(DeleteWorkspace,{ready:true,datasets:[],onBusy(){},guardRef:{current:null},onChanged(){}}));assert.match(empty,/삭제할 자료가 없어요/);
});
test('편집의 JSON 저장 확인은 갱신·삭제 수를 안내하고 결과 미확인 중 취소를 막는다',()=>{
  const preview={dataset_id:'synthetic',token:'synthetic-token',title:'Synthetic',existing:true,changed:true,question_count:2,added:0,modified:1,deactivated:1};
  const html=renderToStaticMarkup(createElement(ImportReview,{preview,busy:false,uncertain:true,error:'Synthetic retry error',onConfirm(){},onCancel(){}}));
  for(const text of ['기존 자료 갱신','삭제된 문항 1','Synthetic retry error','같은 요청으로 다시 확인'])assert.ok(html.includes(text),text);
  const buttons=elements(ImportReview({preview,busy:false,uncertain:true,onConfirm(){},onCancel(){}})).filter(e=>e.type==='button');assert.ok(buttons[0].props.disabled);assert.ok(!buttons[1].props.disabled);
});
