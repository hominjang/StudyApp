import test from 'node:test';
import assert from 'node:assert/strict';
import { build } from 'vite';
import react from '@vitejs/plugin-react';
import { createRequire } from 'node:module';
import { runInNewContext } from 'node:vm';
import { fileURLToPath } from 'node:url';

// 실제 컴포넌트의 이벤트를 실행한다. React hook의 상태만 메모리에 두고 IPC는 가상 응답한다.
// DOM/입력기/네이티브 창 검증을 대신하지 않으며 실제 JSON과 DB는 열지 않는다.
const require = createRequire(import.meta.url);
const realReact = require('react');
async function compile(relative) {
  const entry = fileURLToPath(new URL(`../src/features/authoring/${relative}`, import.meta.url));
  const output = await build({ configFile: false, plugins: [react()], logLevel: 'silent', build: {
    write: false, minify: false, lib: { entry, formats: ['cjs'] },
    rollupOptions: { external: ['react', 'react/jsx-runtime', '@tauri-apps/api/core'], output: { codeSplitting: false } },
  } });
  return (Array.isArray(output) ? output : [output]).flatMap(bundle => bundle.output).find(item => item.type === 'chunk').code;
}
const compiled = Object.fromEntries(await Promise.all(['AuthoringWorkspace.tsx','DraftEditor.tsx','draft.ts','../exam/DatasetScopeCard.tsx','../exam/AnswerInput.tsx','../exam/ExamWorkspace.tsx','../exam/PendingExams.tsx','../exam/StudyWorkspace.tsx','../exam/StudyItemEditor.tsx','../exam/MixedResultWorkspace.tsx'].map(async file => [file, await compile(file)])));
const plain = value => JSON.parse(JSON.stringify(value));
function harness(file, name, props = {}, invoke = async () => { throw new Error('Unexpected IPC'); }) {
  const state = []; let cursor = 0; let changed = false; let effects = []; let tree;
  const hooks = {
    ...realReact,
    useId() { return 'synthetic-id'; },
    useState(initial) {
      const index = cursor++;
      if (!(index in state)) state[index] = typeof initial === 'function' ? initial() : initial;
      return [state[index], value => { const next = typeof value === 'function' ? value(state[index]) : value; if (!Object.is(next,state[index])) { state[index]=next;changed=true; } }];
    },
    useRef(initial) { const index=cursor++; return state[index] ?? (state[index]={current:initial}); },
    useEffect(effect,deps) {
      const index=cursor++; const old=state[index];
      if (!old || !deps || deps.some((value,i)=>!Object.is(value,old.deps?.[i]))) {
        effects.push(()=>{old?.cleanup?.();state[index]={deps,cleanup:effect()};});
      }
    },
  };
  hooks.useLayoutEffect = hooks.useEffect;
  const module={exports:{}};
  runInNewContext(compiled[file],{module,exports:module.exports,require:name=>name==='react'?hooks:name==='@tauri-apps/api/core'?{invoke}:require(name),
    crypto:globalThis.crypto,performance:globalThis.performance,window:{scrollTo(){}},setTimeout:()=>0,clearTimeout(){}});
  function render() {
    for(let i=0;i<30;i++) {
      changed=false;cursor=0;effects=[];tree=module.exports[name](props);
      effects.forEach(effect=>effect()); if(!changed)return tree;
    }
    throw new Error('Render did not settle');
  }
  return { render, exports:module.exports, async act(task) { await task();return render(); } };
}
function elements(tree) {
  if (!tree || typeof tree!=='object')return [];
  if (Array.isArray(tree))return tree.flatMap(elements);
  return [tree,...elements(tree.props?.children)];
}
const find=(tree,name)=>elements(tree).find(e=>e.type?.name===name);
const button=(tree,text)=>elements(tree).find(e=>e.type==='button'&&e.props.children===text);
const saveStatus=tree=>elements(tree).find(e=>e.props?.role==='status'&&e.props.className?.startsWith('author-save-status'))?.props.children;
const short=id=>({id,question:`Synthetic ${id}`,criteria:{type:'short_answer',answer:'alpha',accepted_answers:[]},supplement:{},had_supplement:false,extra:{}});
const sample=()=>({base_version:'2.0',dataset_id:'synthetic',title:'Synthetic',items:['a','b','c','d','e'].map(short),dataset_metadata:null,learning_links:[{item_id:'e',prerequisites:[{dataset_id:'synthetic',item_id:'a'}],stage:null}],extra_learning:{},extra_supplement:{}});
const helpers=harness('draft.ts','unused').exports;

test('저장한 시험의 종료는 확인한 경우에만 해당 시험을 제출하도록 요청한다', async () => {
  const actions = [];
  const view = harness('../exam/PendingExams.tsx','UnfinishedExamActions',{
    exam:{exam_id:'synthetic',question_count:3,answered_count:1},busy:false,
    onResume:id=>actions.push(['resume',id]),onEnd:id=>actions.push(['end',id]),
  });
  let tree = view.render();
  tree = await view.act(()=>button(tree,'이어 풀기').props.onClick());
  tree = await view.act(()=>button(tree,'시험 종료 하기').props.onClick());
  assert.ok(find(tree,'ModalDialog'));
  assert.deepEqual(actions,[['resume','synthetic']]);
  tree = await view.act(()=>button(tree,'취소').props.onClick());
  assert.equal(find(tree,'ModalDialog'),undefined);
  tree = await view.act(()=>button(tree,'시험 종료 하기').props.onClick());
  tree = await view.act(()=>button(tree,'종료 및 제출').props.onClick());
  assert.deepEqual(actions,[['resume','synthetic'],['end','synthetic']]);
});

test('자료 학습의 분야·검색은 함께 전달되고 자료 또는 분야가 바뀌면 페이지가 초기화된다', async () => {
  const requests = [];
  const field = {kind:'named',name:'Core'};
  const view = harness('../exam/StudyWorkspace.tsx','StudyWorkspace',{
    ready:true,datasets:[{dataset_id:'one',title:'One',question_count:25,categories:[{category:field,question_count:22},{category:{kind:'unclassified'},question_count:3}]},
      {dataset_id:'two',title:'Two',question_count:1,categories:[{category:{kind:'unclassified'},question_count:1}]}],
    refresh:0,initialDatasetId:'one',onBusy(){},guardRef:{current:null},
  },async(command,{request})=>{
    assert.equal(command,'browse_study_materials');requests.push(plain(request));
    return {total:25,offset:request.offset,limit:20,items:[]};
  });
  let tree = view.render();
  tree = await view.act(async()=>{});
  const selects = () => elements(tree).filter(e=>e.type==='select');
  assert.equal(selects().length,2);
  tree = await view.act(()=>button(tree,'다음 페이지').props.onClick());
  assert.equal(requests.at(-1).offset,20);
  tree = await view.act(()=>selects()[1].props.onChange({target:{value:'named:Core'}}));
  assert.deepEqual(requests.at(-1),{dataset_id:'one',category:field,search:'',offset:0,limit:20});
  tree = await view.act(()=>elements(tree).find(e=>e.type==='input'&&e.props.type==='search').props.onChange({target:{value:'Synthetic'}}));
  tree = await view.act(()=>elements(tree).find(e=>e.type==='form').props.onSubmit({preventDefault(){}}));
  assert.deepEqual(requests.at(-1),{dataset_id:'one',category:field,search:'Synthetic',offset:0,limit:20});
  tree = await view.act(()=>selects()[0].props.onChange({target:{value:'two'}}));
  assert.equal(selects().length,1);
  assert.deepEqual(requests.at(-1),{dataset_id:'two',category:null,search:'Synthetic',offset:0,limit:20});
});

test('평가 화면은 출제 ID로 현재 답·해설을 열고 저장 중 화면 이동을 막으며 평가 기준을 보존한다', async () => {
  const calls=[];
  const guardRef={current:null};
  const snapshot={type:'short_answer',answer:'alpha',accepted_answers:[]};
  const current={material_hash:'hash-current',dataset_id:'one',item_id:'question',dataset_revision:1,dataset_title:'Synthetic',question:'Synthetic question',criteria:{...snapshot,answer:'beta'},explanation:'Synthetic explanation'};
  const result={exam_id:'synthetic',dataset_titles:['Synthetic'],assessment_status:'complete',counts:{correct:1,partial:0,incorrect:0,ungraded:0},items:[{position:0,dataset_id:'one',item_id:'question',question:'Synthetic question',criteria:snapshot,response_text:'alpha',judgement:'correct',original_judgement:'correct',incorrect_reason:null,is_review_target:false,correct_streak:0,assessment_revision:1}]};
  const view=harness('../exam/MixedResultWorkspace.tsx','MixedResultWorkspace',{
    result,guardRef,onBusy(){},onUpdate(){},onHistory(){},onPrepare(){},
  },async(command,{request})=>{
    calls.push([command,plain(request)]);return {total:1,offset:0,limit:1,items:[current]};
  });
  let tree=view.render();
  tree=await view.act(()=>button(tree,'정답·해설 수정').props.onClick());
  await assert.rejects(guardRef.current.prepareToLeave(),/정답·해설 수정/);
  tree=await view.act(async()=>{});
  assert.deepEqual(calls,[['browse_study_materials',{dataset_id:'one',item_id:'question',search:'',offset:0,limit:1}]]);
  const editor=elements(tree).find(e=>e.props?.answerOnly);assert.ok(editor);assert.equal(editor.props.item,current);
  const saved={criteria:{...snapshot,answer:'gamma'},explanation:'Synthetic revised explanation'};
  tree=await view.act(()=>editor.props.onSaved('관리 자료를 저장했어요.',saved));
  await guardRef.current.prepareToLeave();
  const criteria=elements(tree).filter(e=>e.props?.criteria?.type==='short_answer').map(e=>e.props.criteria.answer);
  assert.deepEqual(criteria,['alpha','gamma']);
  assert.equal(result.items[0].judgement,'correct');
  assert.equal(elements(tree).find(e=>e.props?.answerOnly),undefined);
});

test('답안 단축키는 문항 유형에 맞게 동작하고 한글 조합·키 반복·빈 답안에는 이동하지 않는다', () => {
  const advances = [];
  const props = { initialValue:'', value:'', disabled:false, onChange(){}, onAdvance:text=>advances.push(text) };
  const input = harness('../exam/AnswerInput.tsx','AnswerInput',props).render();
  const raw = '가\r\n나';
  const descriptive = harness('../exam/AnswerInput.tsx','AnswerInput',{...props, mode:'descriptive', initialValue:raw, value:raw}).render();
  const textarea = elements(descriptive).find(element=>element.type==='textarea');
  function press(field, value, overrides = {}) {
    let prevented = false;
    field.props.onKeyDown({ key:'Enter', ctrlKey:false, nativeEvent:{}, currentTarget:{value},
      preventDefault(){prevented = true;}, ...overrides });
    return prevented;
  }

  input.props.onCompositionStart();
  assert.equal(press(input,'한글'),false);
  input.props.onCompositionEnd();
  assert.equal(press(input,'한글',{nativeEvent:{keyCode:229}}),false);
  assert.equal(press(input,'한글',{nativeEvent:{isComposing:true}}),false);
  assert.equal(press(input,' ',{}),true);
  assert.equal(press(input,'한글',{repeat:true}),true);
  assert.equal(press(input,'한글',{ctrlKey:true}),false);
  assert.equal(press(textarea,'가\n나'),false);
  assert.equal(press(textarea,'가\n나',{ctrlKey:true,nativeEvent:{isComposing:true}}),false);
  assert.deepEqual(advances,[]);

  assert.equal(press(input,'한글'),true);
  assert.equal(press(textarea,'가\n나무',{ctrlKey:true}),true);
  assert.deepEqual(advances,['한글','가\r\n나무']);
});

test('단축키 이동은 답안과 위치를 함께 저장하고 마지막 문항에서는 확인 창만 연다', async () => {
  const session = { exam_id:'synthetic-exam', status:'in_progress', revision:0, current_position:0, dataset_titles:['Synthetic'],
    items:[{question:'Synthetic first', item_type:'short_answer', response_text:''},
      {question:'Synthetic last', item_type:'descriptive', response_text:''}] };
  const saves = [];
  const exam = harness('../exam/ExamWorkspace.tsx','ExamWorkspace',{session,onDone(){},onLeave(){},guardRef:{current:null}},
    async (command, {request})=>{
      assert.equal(command,'save_progress');
      saves.push(plain(request));
      return { outcome:'saved', revision:request.revision, status:'in_progress' };
    });
  let tree = exam.render();
  tree = await exam.act(()=>find(tree,'AnswerInput').props.onAdvance('Synthetic first answer'));
  assert.equal(find(tree,'AnswerInput').props.mode,'descriptive');
  let restored = 0;
  find(tree,'AnswerInput').props.inputRef({focus(){restored++;}});
  tree = await exam.act(()=>find(tree,'AnswerInput').props.onAdvance('Synthetic last answer'));
  await new Promise(resolve=>setImmediate(resolve));
  assert.ok(elements(tree).some(element=>element.props?.role==='dialog'));
  assert.equal(saves.length,2);
  assert.deepEqual(saves.map(({current_position,responses})=>[current_position,responses]), [
    [1,['Synthetic first answer','']], [1,['Synthetic first answer','Synthetic last answer']],
  ]);
  tree = await exam.act(()=>button(tree,'답변으로 돌아가기').props.onClick());
  assert.ok(!elements(tree).some(element=>element.props?.role==='dialog'));
  assert.equal(restored,1);
  assert.equal(find(tree,'AnswerInput').props.value,'Synthetic last answer');
});

test('시험 자료 카드는 분야가 있을 때만 펼침 버튼을 표시하고 예외 분류도 선택할 수 있다', async () => {
  const named = {kind:'named',name:'Synthetic scope'};
  const unclassified = {kind:'unclassified'};
  const invalid = {kind:'invalid'};
  const picked = [];
  const props = {
    dataset: {dataset_id:'synthetic',title:'Synthetic',question_count:3,review_target_count:0,
      categories:[named,unclassified,invalid].map(category=>({category,question_count:1}))},
    scope:{datasetId:'synthetic',categories:[named]},
    onToggleAll:()=>picked.push('all'), onToggleCategory:category=>picked.push(category.kind),
  };
  const card = harness('../exam/DatasetScopeCard.tsx','DatasetScopeCard',props);
  let tree = card.render();
  const parent = elements(tree).find(element=>element.type==='input');
  const checkbox = {indeterminate:false};
  parent.props.ref(checkbox);
  assert.equal(parent.props.checked,false);
  assert.equal(checkbox.indeterminate,true);
  assert.equal(elements(tree).find(element=>element.type==='ul').props.hidden,true);
  const expand = elements(tree).find(element=>element.type==='button');
  assert.match(expand.props['aria-label'],/분야 펼치기$/);
  tree = await card.act(()=>expand.props.onClick());
  assert.equal(elements(tree).find(element=>element.type==='ul').props.hidden,false);
  const checks = elements(tree).filter(element=>element.type==='input');
  assert.deepEqual(checks.map(element=>element.props.checked),[false,true,false,false]);
  for (const input of [checks[2], checks[3], checks[0]]) input.props.onChange();
  assert.deepEqual(picked,['unclassified','invalid','all']);

  props.scope = undefined;
  for (const fallbacks of [[], [unclassified], [invalid], [unclassified, invalid]]) {
    props.dataset.categories = fallbacks.map(category=>({category,question_count:1}));
    tree = card.render();
    assert.ok(!elements(tree).some(element=>element.type==='button'));
    const list = elements(tree).find(element=>element.type==='ul');
    if (fallbacks.length === 2) {
      assert.equal(list.props.hidden,false);
      elements(list).find(element=>element.type==='input').props.onChange();
      assert.equal(picked.at(-1),'unclassified');
    } else {
      assert.ok(!list);
      if (fallbacks.length === 1) {
        const note = elements(tree).find(element=>element.type==='small').props.children;
        assert.match(note.join(''),fallbacks[0] === invalid ? /분류할 수 없음/ : /미분류/);
      }
    }
  }
});

test('번호 이동은 양방향 끼워 넣기이며 ID·내용·연결을 그대로 보존한다',()=>{
  const original=sample();
  const moved=helpers.moveItemTo(original,4,1);
  assert.deepEqual(plain(moved.items.map(i=>i.id)),['a','e','b','c','d']);
  assert.equal(moved.items[1],original.items[4]);assert.equal(moved.learning_links,original.learning_links);
  const down=helpers.moveItemTo(moved,0,4);assert.deepEqual(plain(down.items.map(i=>i.id)),['e','b','c','d','a']);
  assert.deepEqual(original.items.map(i=>i.id),['a','b','c','d','e']);
  for(const [from,to] of [[-1,0],[0,-1],[0,5],[5,0],[0,1.5],[NaN,1],[0,Infinity],[0,0]]) assert.equal(helpers.moveItemTo(original,from,to),original);
  assert.deepEqual(plain(helpers.moveItem(original,4,-1).items.map(i=>i.id)),['a','b','c','e','d']);
});

test('변경 표시는 추가·내용/보충/연결 수정·순서를 구분하고 되돌림·저장 기준 갱신을 반영한다',()=>{
  const base=sample();const current=structuredClone(base);
  current.items[0].criteria.answer='beta';current.items[1].supplement={explanation:'Synthetic note'};
  current.learning_links[0].stage='foundation';current.items.push(short('new'));
  const changes=helpers.itemChanges(current,base);
  for(const id of ['a','b','e'])assert.ok(changes.get(id).modified);
  assert.ok(changes.get('new').added);assert.ok(!changes.get('c').modified);
  assert.ok([...helpers.itemChanges(current,null).values()].every(change=>change.added));
  assert.ok([...helpers.itemChanges(current,current).values()].every(change=>!change.added&&!change.modified&&!change.moved));
  assert.ok(!helpers.itemChanges(base,structuredClone(base)).get('a').modified);
  const reordered=helpers.moveItemTo(base,4,1);assert.ok(helpers.itemChanges(reordered,base).get('e').moved);
  assert.ok(!helpers.itemChanges(reordered,base).get('e').modified);
  assert.ok(!helpers.itemChanges(base,{...base,items:base.items.map(i=>({...i,supplement:{...i.supplement}}))}).get('a').modified);
});

test('이동 입력은 범위를 검사하고 선택 문항은 이동한 번호를 따라간다',async()=>{
  const positions=[];const control=harness('DraftEditor.tsx','MoveItemControl',{position:5,total:5,onMove:value=>positions.push(value)});
  let tree=control.render();
  for(const value of ['', '0','6','1.5']) {
    tree=await control.act(()=>elements(tree).find(e=>e.type==='input').props.onChange({target:{value}}));
    tree=await control.act(()=>button(tree,'해당 번호로 이동').props.onClick());
    assert.ok(elements(tree).some(e=>e.props?.role==='alert'));assert.equal(positions.length,0);
  }
  tree=await control.act(()=>elements(tree).find(e=>e.type==='input').props.onChange({target:{value:'4'}}));
  await control.act(()=>button(tree,'해당 번호로 이동').props.onClick());assert.deepEqual(positions,[4]);
  let value=sample();let editor;
  const props={draft:value,baseline:structuredClone(value),report:null,persisted:new Set(value.items.map(i=>i.id)),onChange:next=>{props.draft=next;}};
  editor=harness('DraftEditor.tsx','DraftEditor',props);tree=editor.render();
  tree=await editor.act(()=>elements(tree).filter(e=>e.type==='button'&&e.props.className?.includes('author-item-button'))[4].props.onClick());
  tree=await editor.act(()=>find(tree,'ItemForm').props.onChange(helpers.moveItemTo(props.draft,4,3)));
  assert.equal(find(tree,'ItemForm').props.index,3);assert.equal(props.draft.items[3].id,'e');
});

function workspace({external=false,failReopen=false,failApply=false,invalid=false,failSave=false}={}) {
  const calls=[];const notifications=[];const baseline=sample();let stored;let opens=0;let attempts=0;
  const props={ready:true,datasets:[],onBusy(){},guardRef:{current:null},initialAction:external?'file':'new',onImported:(...args)=>notifications.push(plain(args))};
  const editor=harness('AuthoringWorkspace.tsx','AuthoringWorkspace',props,async(command,args)=>{
    calls.push({command,args:plain(args??{})});
    if(command==='authoring_open_file')return {draft:baseline,session_id:''};
    if(command==='authoring_validate')return {version:'2.0',errors:invalid?[{path:'title',code:'required'}]:[],warnings:[]};
    if(command==='authoring_preview_save'){stored=structuredClone(args.draft);return {dataset_id:stored.dataset_id,token:'synthetic-token',title:stored.title,existing:true,changed:true,question_count:stored.items.length,added:0,modified:1,deactivated:0};}
    if(command==='apply_import'){if(failApply&&attempts++===0)throw {retryable:true};return {dataset_id:stored.dataset_id,changed:true,question_count:stored.items.length};}
    if(command==='authoring_save') {if(failSave)throw {code:'SyntheticFailure'};stored=structuredClone(args.draft);return {status:'saved',backups:[],journal_left:false};}
    if(command==='authoring_open_dataset'){if(failReopen&&opens++===0)throw {code:'SyntheticReadFailure'};return {draft:{...stored,base_version:'2.0'},session_id:'managed-session'};}
    throw new Error(`Unexpected IPC ${command}`);
  });
  return {editor,calls,notifications,props};
}
async function start(context,external=false) {
  // 초기 effect가 외부 파일을 비동기로 열 때도 완료를 기다린다.
  let tree=context.editor.render();await new Promise(resolve=>setImmediate(resolve));tree=context.editor.render();
  if(!external)tree=await context.editor.act(()=>find(tree,'DraftEditor').props.onChange({...sample(),base_version:null}));
  return tree;
}

test('임시 저장은 버튼 옆에 완료를 알리고 새 편집에서는 미저장 상태로 바뀐다',async()=>{
  const c=workspace();let tree=await start(c);
  tree=await c.editor.act(()=>find(tree,'AuthoringActions').props.onSave());
  let form=find(tree,'DraftEditor');assert.ok(form);assert.equal(form.props.draft.base_version,'2.0');assert.equal(form.props.baseline,form.props.draft);
  assert.match(saveStatus(tree),/^임시 저장 완료/);
  assert.equal(c.notifications[0][2],false);assert.equal(c.calls.filter(c=>c.command==='authoring_save').length,1);
  tree=await c.editor.act(()=>form.props.onChange({...form.props.draft,title:'Synthetic changed'}));
  assert.equal(saveStatus(tree),'저장하지 않은 변경 있음');
  tree=await c.editor.act(()=>find(tree,'AuthoringActions').props.onSave());
  assert.equal(c.calls.filter(c=>c.command==='authoring_save')[1].args.sessionId,'managed-session');assert.ok(find(tree,'DraftEditor'));
  assert.equal(find(tree,'DraftEditor').props.persisted.size,5);
});

test('저장 후 학습하기는 성공 때만 편집을 닫고 저장한 자료를 전달한다',async()=>{
  const c=workspace();let tree=await start(c);
  tree=await c.editor.act(()=>find(tree,'AuthoringActions').props.onSaveAndStudy());
  assert.ok(!find(tree,'DraftEditor'));assert.equal(c.notifications[0][2],true);assert.equal(c.notifications[0][0].dataset_id,'synthetic');
  assert.ok(!c.calls.some(c=>c.command==='authoring_open_dataset'));
  for(const options of [{invalid:true},{failSave:true}]) {
    const failed=workspace(options);let tree=await start(failed);
    tree=await failed.editor.act(()=>find(tree,'AuthoringActions').props.onSaveAndStudy());
    assert.ok(find(tree,'DraftEditor'));assert.equal(failed.notifications.length,0);
  }
});

test('외부 JSON 미리보기·취소·불명확한 결과 재시도에서도 선택한 저장 후 동작을 유지한다',async()=>{
  for(const study of [false,true]) {
    const c=workspace({external:true,failApply:true});let tree=await start(c,true);
    tree=await c.editor.act(()=>find(tree,'AuthoringActions').props[study?'onSaveAndStudy':'onSave']());
    tree=await c.editor.act(()=>find(tree,'ImportReview').props.onCancel());assert.ok(find(tree,'DraftEditor'));assert.equal(c.notifications.length,0);
    tree=await c.editor.act(()=>find(tree,'AuthoringActions').props[study?'onSaveAndStudy':'onSave']());
    tree=await c.editor.act(()=>find(tree,'ImportReview').props.onConfirm());
    assert.ok(find(tree,'ImportReview').props.uncertain);assert.ok(find(tree,'AuthoringActions').props.busy);
    assert.doesNotMatch(saveStatus(tree)??'',/임시 저장 완료/);
    tree=await c.editor.act(()=>find(tree,'ImportReview').props.onConfirm());
    assert.equal(c.notifications[0][2],study);assert.equal(!!find(tree,'DraftEditor'),!study);
    if(!study)assert.match(saveStatus(tree),/^임시 저장 완료/);
    const tokens=c.calls.filter(c=>c.command==='apply_import').map(c=>c.args.token);assert.deepEqual(tokens,['synthetic-token','synthetic-token']);
  }
});

test('저장 성공 뒤 연결만 실패하면 저장을 반복하지 않고 재연결한다',async()=>{
  const c=workspace({failReopen:true});let tree=await start(c);
  tree=await c.editor.act(()=>find(tree,'AuthoringActions').props.onSave());
  assert.ok(find(tree,'AuthoringActions').props.busy);assert.ok(button(tree,'편집 연결 다시 시도'));assert.equal(c.notifications[0][2],false);
  tree=await c.editor.act(()=>button(tree,'편집 연결 다시 시도').props.onClick());
  assert.equal(c.calls.filter(c=>c.command==='authoring_save').length,1);assert.ok(!find(tree,'AuthoringActions').props.busy);
  assert.equal(find(tree,'DraftEditor').props.draft.dataset_id,'synthetic');
});
