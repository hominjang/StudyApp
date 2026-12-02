import { useEffect, useRef, useState } from 'react';
import type { MutableRefObject } from 'react';
import type { ExamGuard } from '../exam/ExamWorkspace';
import { describeError } from '../../bridge/desktop';
import type { DatasetSummary } from '../../bridge/desktop';
import type { ImportResult } from '../../bridge/transfer';
import type { ImportPreview } from '../../bridge/transfer';
import { applyImport } from '../../bridge/transfer';
import { openDataset, openFile, readPaste, saveDraft, validateDraft,previewDraftSave } from '../../bridge/authoring';
import type { Draft, DraftReport } from '../../bridge/authoring';
import { describePath, emptyDraft, issueMessage } from './draft';
import { DraftEditor } from './DraftEditor';
import { AuthoringStart, AuthoringActions } from './AuthoringStart';
import type { StartView } from './AuthoringStart';
import { AuthoringHelp } from './AuthoringHelp';
import { ImportReview } from './ImportReview';

export function AuthoringWorkspace({ ready, datasets, onBusy, guardRef, onImported,initialAction }: {
  ready: boolean; datasets: DatasetSummary[]; onBusy: (busy: boolean) => void; guardRef: MutableRefObject<ExamGuard | null>; onImported: (result: ImportResult,notice?:string) => void;
  initialAction?:'new'|'file'|null;
}) {
  const [draft,setDraft]=useState<Draft|null>(null);
  const [saved,setSaved]=useState('');
  const [session,setSession]=useState('');
  const [persisted,setPersisted]=useState<ReadonlySet<string>>(new Set());
  const [report,setReport]=useState<DraftReport|null>(null);
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState<string|null>(null);
  const [notice,setNotice]=useState<string|null>(null);
  const [view,setView]=useState<StartView>('choose');
  const [paste,setPaste]=useState({learning:'',supplement:''});
  const [discard,setDiscard]=useState(false);
  const [preview,setPreview]=useState<ImportPreview|null>(null);
  const [uncertain,setUncertain]=useState(false);
  const active=useRef(false);
  const started=useRef(false);
  const dirty=draft ? JSON.stringify(draft)!==saved : view==='paste' && !!(paste.learning || paste.supplement);
  const locked=busy||!!preview||uncertain;
  const state=useRef({dirty,busy,reviewing:false});state.current={dirty,busy,reviewing:!!preview||uncertain};
  useEffect(()=>{onBusy(dirty||locked);},[dirty,locked,onBusy]);
  useEffect(()=>{
    const guard:ExamGuard={prepareToLeave:async()=>{if(state.current.busy||state.current.dirty||state.current.reviewing)throw new Error('자료 저장·갱신을 확인하거나 취소한 뒤 창을 닫아주세요.');}};
    guardRef.current=guard;return()=>{if(guardRef.current===guard)guardRef.current=null;onBusy(false);};
  },[guardRef,onBusy]);
  useEffect(()=>{
    if(!draft||!ready){setReport(null);return;}
    let cancelled=false;
    const timer=setTimeout(()=>{validateDraft(draft).then(r=>{if(!cancelled)setReport(r);}).catch(e=>{if(!cancelled)setError(describeError(e));});},250);
    return()=>{cancelled=true;clearTimeout(timer);};
  },[draft,ready]);
  async function run(task:()=>Promise<void>){if(active.current)return;active.current=true;setBusy(true);setError(null);try{await task();}catch(e){setError(describeError(e));}finally{active.current=false;setBusy(false);}}
  function load(next:Draft,id=''){setDraft(next);setSaved(JSON.stringify(next));setSession(id);setPersisted(new Set(next.base_version?next.items.map(i=>i.id):[]));setReport(null);setView('choose');setDiscard(false);setPreview(null);setUncertain(false);}
  const edit=(id:string)=>run(async()=>{const opened=await openDataset(id);load(opened.draft,opened.session_id);setNotice(opened.recovered?'중단된 저장을 복구했어요.':null);});
  const external=()=>run(async()=>{const opened=await openFile();if(opened){load(opened.draft);setNotice('외부 파일은 바꾸지 않아요. 저장할 때 추가·갱신 내용을 확인한 뒤 적용해요.');}});
  const save=()=>run(async()=>{
    if(!draft)return;
    const check=await validateDraft(draft);setReport(check);if(check.errors.length)return;
    if(!session&&(draft.base_version!==null||datasets.some(d=>d.dataset_id===draft.dataset_id))){setPreview(await previewDraftSave(draft));return;}
    const result=await saveDraft(session,draft);
    const notice=result.status==='saved'?`저장했어요. 방금 저장한 자료로 학습을 시작해보세요.${result.backups.length?' 이전 파일은 version 폴더에 백업했어요.':''}${result.journal_left?' 저장 기록은 다음 열기에서 정리해요.':''}`:'변경된 내용이 없어요. 이 자료로 학습을 시작해보세요.';
    const completed={dataset_id:draft.dataset_id,changed:result.status==='saved',question_count:draft.items.length};
    close();onImported(completed,notice);
  });
  const confirmImport=()=>run(async()=>{
    if(!preview)return;
    let result:ImportResult;
    try{result=await applyImport(preview.token);}catch(e){
      const rejected=!!e&&typeof e==='object'&&'retryable'in e&&e.retryable===false;
      setUncertain(!rejected);if(rejected)setPreview(null);setError(describeError(e));return;
    }
    close();onImported(result,result.changed?'자료를 저장했어요. 방금 저장한 자료로 학습을 시작해보세요.':'현재 자료와 같아 중복 추가하지 않았어요. 이 자료로 학습을 시작해보세요.');
  });
  function close(){setDraft(null);setSaved('');setSession('');setView('choose');setPaste({learning:'',supplement:''});setDiscard(false);setReport(null);setNotice(null);setError(null);setPreview(null);setUncertain(false);}
  function choose(view:StartView){setView(view);setError(null);setNotice(null);setDiscard(false);}
  useEffect(()=>{
    if(started.current||!ready||!initialAction)return;
    started.current=true;
    if(initialAction==='new')load(emptyDraft());else void external();
  },[initialAction,ready]);
  const errors=report?.errors??[];
  return <>
    <div className="page-heading"><div className="eyebrow">WRITE YOUR MATERIALS</div><h1>자료를 작성하고 편집해요</h1><p>문항을 직접 만들거나 수정하고, JSON을 불러와 학습 자료로 저장해요.</p></div>
    {notice&&<p role="status" className="setup-notice">{notice}</p>}
    {error&&!preview&&<div role="alert" className="error-banner">{error}</div>}
    {busy&&<p role="status">처리하고 있어요…</p>}
    {!draft&&<AuthoringStart view={view} datasets={datasets} disabled={!ready||busy}
      paste={paste} onExisting={()=>choose('existing')} onNew={()=>{load(emptyDraft());setNotice(null);setError(null);}}
      onFile={external} onPaste={()=>choose('paste')} onOpenDataset={edit} onPasteChange={setPaste}
      onReadPaste={()=>run(async()=>{load(await readPaste(paste.learning,paste.supplement||null));setPaste({learning:'',supplement:''});})}
      onBack={()=>dirty?setDiscard(true):close()} />}
    {discard&&<div role="alert" className="setup-notice">저장하지 않은 변경을 버릴까요?<button className="secondary-button" disabled={busy} onClick={close}>변경 버리고 닫기</button><button className="secondary-button" disabled={busy} onClick={()=>setDiscard(false)}>계속 편집</button></div>}
    {draft&&<section className="author-workspace" aria-label="자료 편집">
      <fieldset className="author-fields" disabled={!ready||locked}><legend className="visually-hidden">자료 내용</legend><DraftEditor draft={draft} report={report} persisted={persisted} onChange={setDraft}/></fieldset>
      {errors.length>0&&<details className="author-issues" open><summary>저장 전에 고칠 곳 {errors.length}개</summary><ul>{errors.slice(0,50).map((e,i)=><li key={i}>{describePath(draft,e.path)} — {issueMessage(e.code)}</li>)}</ul></details>}
      <div className="author-toolbar"><span>{session?'관리 자료 편집 중':'새 자료'}{dirty?' · 저장하지 않은 변경 있음':''}</span><AuthoringActions canSave={ready&&errors.length===0} busy={locked} onSave={save} onClose={()=>dirty?setDiscard(true):close()} /></div>
    </section>}
    {preview&&<ImportReview preview={preview} busy={busy} uncertain={uncertain} error={error} onConfirm={confirmImport} onCancel={()=>setPreview(null)}/>}
    <AuthoringHelp />
  </>;
}
