import type { ImportPreview } from '../../bridge/transfer';
import { ModalDialog } from '../../components/ModalDialog';

export function ImportSummary({preview}:{preview:ImportPreview}) {
  return <section className="import-summary" aria-label="자료 적용 미리보기"><h2>{preview.title}</h2><p>{preview.existing?'기존 자료 갱신':'새 자료 추가'} · {preview.question_count}문항</p>
    {preview.existing&&<p className="import-warning">이 파일의 문항이 앞으로 출제할 전체 목록이 돼요. 파일에서 빠진 문항은 출제 목록에서 삭제되고, 지난 시험·답변·학습 기록은 그대로예요.</p>}
    {preview.existing&&<p className="import-warning">해설·보충 정보·기초 연결도 편집한 내용으로 교체해요. 비운 내용은 삭제돼요.</p>}
    {!preview.changed&&<p role="status">현재 자료와 같아요. 중복으로 추가하지 않아요.</p>}
  </section>;
}
export function ImportCounts({preview}:{preview:ImportPreview}) {
  return <small className="import-counts" aria-label="바뀌는 문항">추가된 문항 {preview.added} · 수정된 문항 {preview.modified} · 삭제된 문항 {preview.deactivated}</small>;
}
export function ImportReview({preview,busy,uncertain,error,onConfirm,onCancel}:{preview:ImportPreview;busy:boolean;uncertain:boolean;error?:string|null;onConfirm:()=>void;onCancel:()=>void}) {
  return <ModalDialog label="불러온 자료 저장 확인" busy={busy||uncertain} onDismiss={onCancel}><h2>불러온 자료를 저장할까요?</h2><ImportSummary preview={preview}/><ImportCounts preview={preview}/>
    {uncertain&&<p role="alert">저장 결과를 확인하지 못했어요. 같은 요청으로 다시 확인해주세요.</p>}
    {error&&<p role="alert" className="error-banner">{error}</p>}
    <div className="dialog-actions"><button className="secondary-button" autoFocus disabled={busy||uncertain} onClick={onCancel}>취소</button><button className="primary-button" disabled={busy} onClick={onConfirm}>{uncertain?'같은 요청으로 다시 확인':preview.existing?'갱신 적용':'자료 저장'}</button></div>
  </ModalDialog>;
}
