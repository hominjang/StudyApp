import { useState } from 'react';
import { ModalDialog } from '../../components/ModalDialog';

const KEY='StudyApp.study.blur-answers.v1';
type Preferences=Pick<Storage,'getItem'|'setItem'>;
export function readBlurPreference(storage?:Preferences):boolean {
  try {return (storage??(typeof window==='undefined'?null:window.localStorage))?.getItem(KEY)==='true';}catch{return false;}
}
export function writeBlurPreference(value:boolean,storage?:Preferences):void {
  try {(storage??(typeof window==='undefined'?null:window.localStorage))?.setItem(KEY,String(value));}catch{/* The option still applies for this session. */}
}
export function StudyOptions({value,onApply,onDismiss}:{value:boolean;onApply:(value:boolean)=>void;onDismiss:()=>void}) {
  const [draft,setDraft]=useState(value);
  return <ModalDialog label="학습 옵션" onDismiss={onDismiss}>
    <h2>학습 옵션</h2><label className="study-option-toggle"><span><strong>답 블러 처리</strong><small>정답과 해설을 가리고, 클릭하면 보여줘요.</small></span><input type="checkbox" role="switch" checked={draft} onChange={e=>setDraft(e.target.checked)}/><span aria-hidden="true">{draft?'ON':'OFF'}</span></label>
    <div className="dialog-actions"><button className="secondary-button" onClick={onDismiss}>취소</button><button className="primary-button" onClick={()=>onApply(draft)}>적용</button></div>
  </ModalDialog>;
}
