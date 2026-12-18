import { useRef, useState } from 'react';
import { describeError } from '../../bridge/desktop';
import type { StudyCriteria, StudyItem } from '../../bridge/study';
import { studyEditItem } from '../../bridge/authoring';
import { LineField, ListField, TextField } from '../authoring/DraftEditor';



/**
 * 자료 학습 카드에서 한 문항을 고친다. 원본 JSON 파일을 백업 후 고치고 같은 내용을 앱에도 반영한다.
 * 유형 변경·문항 추가/삭제는 자료 작성·편집에서 한다.
 */
export function StudyItemEditor({ item, onSaved, onCancel, onBusy, answerOnly = false }: { item: StudyItem; onSaved: (message: string, updated: Pick<StudyItem, 'criteria' | 'explanation'>) => void; onCancel: () => void; onBusy: (busy: boolean) => void; answerOnly?: boolean }) {
  const [question, setQuestion] = useState(item.question);
  const [criteria, setCriteria] = useState<StudyCriteria>(item.criteria);
  const [explanation, setExplanation] = useState(item.explanation ?? '');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const active = useRef(false);
  async function run(task: () => Promise<void>) {
    if (active.current) return;
    active.current = true; setBusy(true); onBusy(true); setError(null);
    try { await task(); } finally { active.current = false; setBusy(false); onBusy(false); }
  }
  async function attempt() {
    try {
      const result = await studyEditItem({ expected_hash: item.material_hash, dataset_id: item.dataset_id, item_id: item.item_id, question, criteria, explanation: explanation === '' ? null : explanation });
      onSaved(result.file_changed ? `관리 자료를 저장했어요. 이전 파일은 ${result.backups.join(', ')}에 백업했어요.` : '원본 파일과 같아 바꾼 내용이 없어요.',
        { criteria, explanation: explanation === '' ? null : explanation });
    } catch (cause) {
      setError(describeError(cause));
    }
  }
  const save = () => run(attempt);
  const locked = busy;
  return <section className="material-editor" aria-label="문항 수정">
    <h3>{answerOnly ? '현재 관리 자료의 정답·해설 수정' : '문항 수정'}</h3>
    <p>data 폴더의 관리 JSON을 백업한 뒤 수정해요. 이미 시작한 시험의 문항·답변·판정과 학습 기록은 그대로예요. 질문의 뜻이 달라진다면 자료 작성·편집에서 새 문항으로 만들어주세요.</p>
    <fieldset disabled={locked}><legend className="visually-hidden">수정할 내용</legend>
      {answerOnly ? <><strong>현재 질문</strong><p className="answer-original">{question}</p></> : <TextField label="질문" value={question} maxLength={16384} onChange={setQuestion} />}
      {criteria.type === 'short_answer' ? <>
        <LineField label="대표 정답" value={criteria.answer} maxLength={4096} onChange={(answer) => setCriteria({ ...criteria, answer })} />
        <p>정답과 각 허용 표기는 4단어 이하예요. 입력한 그대로 완전 일치로 채점해요.</p>
        <ListField label="허용 표기" values={criteria.accepted_answers} path="accepted_answers" issues={[]} maxLength={4096} addLabel="허용 표기 추가" onChange={(accepted_answers) => setCriteria({ ...criteria, accepted_answers })} />
      </> : <>
        <TextField label="참고 답안" value={criteria.reference_answer} rows={5} maxLength={65536} onChange={(reference_answer) => setCriteria({ ...criteria, reference_answer })} />
        <ListField label="핵심 내용" values={criteria.key_points} path="key_points" issues={[]} multiline minimum={1} maxLength={8192} addLabel="핵심 내용 추가" onChange={(key_points) => setCriteria({ ...criteria, key_points })} />
      </>}
      <TextField label="해설" value={explanation} maxLength={65536} onChange={setExplanation} />
    </fieldset>
    {error && <div className="error-banner" role="alert">{error}</div>}
    <div className="material-editor-actions">
      <button className="secondary-button" disabled={busy} onClick={save}>{busy ? '저장 중…' : '수정 저장'}</button>
      <button className="secondary-button" disabled={busy} onClick={onCancel}>취소</button>
    </div>
  </section>;
}
