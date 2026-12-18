import type { DatasetSummary } from '../../bridge/desktop';

export type StartView = 'choose' | 'existing' | 'paste';
export type PasteContent = { learning: string; supplement: string };

export function AuthoringStart({ view, datasets, disabled, paste, onExisting, onNew, onFile, onPaste,
  onOpenDataset, onPasteChange, onReadPaste, onBack }: {
  view: StartView; datasets: DatasetSummary[]; disabled: boolean; paste: PasteContent;
  onExisting: () => void; onNew: () => void; onFile: () => void; onPaste: () => void;
  onOpenDataset: (id: string) => void; onPasteChange: (value: PasteContent) => void;
  onReadPaste: () => void; onBack: () => void;
}) {
  if (view === 'existing') return <section className="author-start" aria-label="기존 자료 편집">
    <h2>기존 자료 편집</h2><p>수정할 자료를 선택하세요.</p>
    {datasets.length === 0 ? <p role="status">편집할 자료가 없어요. 새로 만들거나 JSON을 불러오세요.</p>
      : <ul className="author-dataset-list">{datasets.map(d => <li key={d.dataset_id}><button className="author-entry" disabled={disabled} onClick={() => onOpenDataset(d.dataset_id)}><strong>{d.title}</strong><span>{d.question_count}문항</span></button></li>)}</ul>}
    <button className="secondary-button" disabled={disabled} onClick={onBack}>돌아가기</button>
  </section>;
  if (view === 'paste') return <section className="author-start" aria-label="JSON 직접 입력">
    <h2>JSON 직접 입력</h2><p>학습 JSON과 필요한 보충 JSON을 입력한 뒤 편집기로 여세요.</p>
    <label className="author-field">학습 JSON<textarea rows={8} disabled={disabled} value={paste.learning} onChange={e => onPasteChange({ ...paste, learning: e.target.value })} /></label>
    <label className="author-field">보충 JSON (선택)<textarea rows={5} disabled={disabled} value={paste.supplement} onChange={e => onPasteChange({ ...paste, supplement: e.target.value })} /></label>
    <div className="import-actions"><button className="secondary-button" disabled={disabled || !paste.learning} onClick={onReadPaste}>편집기로 열기</button><button className="secondary-button" disabled={disabled} onClick={onBack}>돌아가기</button></div>
  </section>;
  return <section className="author-start" aria-label="편집 시작">
    <div className="author-entry-grid">
      <button className="author-entry" disabled={disabled} onClick={onExisting}><strong>기존 자료 편집</strong><span>저장된 자료를 골라 수정해요.</span></button>
      <button className="author-entry" disabled={disabled} onClick={onNew}><strong>새로 만들기</strong><span>빈 양식에 질문과 정답을 작성해요.</span></button>
      <button className="author-entry" disabled={disabled} onClick={onFile}><strong>JSON 불러오기</strong><span>파일을 열어 확인하고 편집해요.</span></button>
      <button className="author-entry" disabled={disabled} onClick={onPaste}><strong>JSON 직접 입력</strong><span>JSON을 입력하거나 붙여 넣어 편집해요.</span></button>
    </div>
  </section>;
}

export function AuthoringActions({ canSave, busy, onSave, onSaveAndStudy, onClose }: {
  canSave: boolean; busy: boolean; onSave: () => void; onSaveAndStudy: () => void; onClose: () => void;
}) {
  return <div className="author-editor-actions" aria-label="편집 동작">
    <button className="primary-button author-action-button" disabled={!canSave || busy} onClick={onSave}>임시 저장</button>
    <button className="secondary-button author-action-button" disabled={!canSave || busy} onClick={onSaveAndStudy}>저장 후 학습하기</button>
    <button className="secondary-button author-action-button" disabled={busy} onClick={onClose}>편집 닫기</button>
  </div>;
}
