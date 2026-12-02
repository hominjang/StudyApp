import { useEffect, useRef, useState } from 'react';
import type { MutableRefObject } from 'react';
import type { DatasetSummary } from '../../bridge/desktop';
import { describeError } from '../../bridge/desktop';
import { previewDeleteMaterial, deleteMaterial } from '../../bridge/materials';
import type { DeletePreview } from '../../bridge/materials';
import { ModalDialog } from '../../components/ModalDialog';
import type { ExamGuard } from '../exam/ExamWorkspace';

type Intent=DeletePreview & {request_id:string};
export function DeleteConfirmation({ intent,busy,uncertain,error,onConfirm,onCancel }: {
  intent:DeletePreview;busy:boolean;uncertain:boolean;error?:string|null;onConfirm:()=>void;onCancel:()=>void;
}) {
  return <ModalDialog label="자료 삭제 확인" busy={busy||uncertain} onDismiss={onCancel}>
    <h2>이 자료를 삭제할까요?</h2><p><strong>{intent.title}</strong> · {intent.question_count}문항</p>
    <p>자료의 질문·정답·보충 파일과 수정 전 백업을 삭제해요. 이 작업은 되돌릴 수 없어요.</p>
    <p>진행 중 시험과 지난 시험·답변·평가·복습 기록은 그대로 보존해요. 다른 자료에서 연결한 기초 문항은 더 이상 열 수 없을 수 있어요.</p>
    {uncertain&&<p role="alert">삭제 결과를 확인하지 못했어요. 같은 요청으로 다시 확인해주세요.</p>}
    {error&&<p role="alert" className="error-banner">{error}</p>}
    <div className="dialog-actions"><button className="secondary-button" autoFocus disabled={busy||uncertain} onClick={onCancel}>취소</button><button className="danger-button" disabled={busy} onClick={onConfirm}>{uncertain?'같은 요청으로 다시 확인':'자료 삭제'}</button></div>
  </ModalDialog>;
}
export function DeleteWorkspace({ready,datasets,onBusy,guardRef,onChanged}: {
  ready:boolean;datasets:DatasetSummary[];onBusy:(busy:boolean)=>void;guardRef:MutableRefObject<ExamGuard|null>;onChanged:(deletedId:string|null)=>void;
}) {
  const [intent,setIntent]=useState<Intent|null>(null);
  const [busy,setBusy]=useState(false);const [uncertain,setUncertain]=useState(false);
  const [error,setError]=useState<string|null>(null);const [notice,setNotice]=useState<string|null>(null);
  const active=useRef(false);const state=useRef({busy,uncertain,intent:!!intent});state.current={busy,uncertain,intent:!!intent};
  useEffect(()=>{onBusy(busy||uncertain||!!intent);},[busy,uncertain,intent,onBusy]);
  useEffect(()=>{const guard:ExamGuard={prepareToLeave:async()=>{if(state.current.busy||state.current.uncertain||state.current.intent)throw new Error('자료 삭제를 확인하거나 취소한 뒤 닫아주세요.');}};guardRef.current=guard;return()=>{if(guardRef.current===guard)guardRef.current=null;onBusy(false);};},[guardRef,onBusy]);
  async function select(id:string){if(active.current)return;active.current=true;setBusy(true);setError(null);setNotice(null);try{setIntent({...await previewDeleteMaterial(id),request_id:crypto.randomUUID()});}catch(e){setError(describeError(e));onChanged(null);}finally{active.current=false;setBusy(false);}}
  async function remove(){if(!intent||active.current)return;active.current=true;setBusy(true);setError(null);try{
    const result=await deleteMaterial({request_id:intent.request_id,dataset_id:intent.dataset_id,expected_hash:intent.expected_hash});
    setIntent(null);setUncertain(false);setNotice(result.files_removed?'자료를 삭제했어요. 시험과 학습 기록은 보존했어요.':'자료 목록에서 제거했어요. 일부 파일이 사용 중이라 디스크 정리는 완료하지 못했어요.');onChanged(result.dataset_id);
  }catch(e){setError(describeError(e));const rejected=!!e&&typeof e==='object'&&'retryable'in e&&e.retryable===false;setUncertain(!rejected);if(rejected){setIntent(null);onChanged(null);}}finally{active.current=false;setBusy(false);}}
  return <>
    <div className="page-heading"><div className="eyebrow">MANAGE MATERIALS</div><h1>자료 삭제</h1><p>더 이상 사용하지 않는 자료를 선택해 삭제해요. 시험과 학습 기록은 보존해요.</p></div>
    {notice&&<p role="status" className="setup-notice">{notice}</p>}{error&&!intent&&<div role="alert" className="error-banner">{error}</div>}
    <section className="author-start" aria-label="삭제할 자료 목록">
      {datasets.length===0?<p role="status">삭제할 자료가 없어요.</p>:<ul className="delete-material-list">{datasets.map(d=><li key={d.dataset_id}><div><strong>{d.title}</strong><span>{d.question_count}문항</span></div><button className="danger-button" disabled={!ready||busy||!!intent} onClick={()=>select(d.dataset_id)} aria-label={`${d.title} 삭제`}>삭제</button></li>)}</ul>}
    </section>
    {intent&&<DeleteConfirmation intent={intent} busy={busy} uncertain={uncertain} error={error} onConfirm={remove} onCancel={()=>setIntent(null)}/>}
  </>;
}
