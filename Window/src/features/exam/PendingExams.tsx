import { useState } from 'react';
import type { PendingExam } from '../../bridge/desktop';
import { ModalDialog } from '../../components/ModalDialog';

export function UnfinishedExamActions({ exam, busy, onResume, onEnd }: {
  exam: { exam_id: string; answered_count: number; question_count: number };
  busy: boolean; onResume: (id: string) => void; onEnd: (id: string) => void;
}) {
  const [confirm, setConfirm] = useState(false);
  return <div className="unfinished-actions">
    <button disabled={busy} className="secondary-button" onClick={() => onResume(exam.exam_id)}>이어 풀기</button>
    <button disabled={busy} className="secondary-button" onClick={() => setConfirm(true)}>시험 종료 하기</button>
    {confirm && <ModalDialog label="시험 종료 확인" busy={busy} onDismiss={() => setConfirm(false)}>
      <h2>시험을 종료할까요?</h2>
      <p>마지막으로 저장한 답변을 제출하고 평가 화면으로 이동해요. 미응답 {exam.question_count - exam.answered_count}문항은 오답으로 기록돼요.</p>
      <div className="dialog-actions">
        <button disabled={busy} className="secondary-button" onClick={() => setConfirm(false)}>취소</button>
        <button disabled={busy} className="primary-button" onClick={() => { setConfirm(false); onEnd(exam.exam_id); }}>종료 및 제출</button>
      </div>
    </ModalDialog>}
  </div>;
}

export function PendingExams({ exams, busy, onResume, onEnd }: { exams: PendingExam[]; busy: boolean; onResume: (id: string) => void; onEnd: (id: string) => void }) {
  return <section className="pending-exams" aria-label="중단한 시험 이어 풀기">
    <div className="section-heading"><h2>이어서 학습하기</h2><span className="subtle-tag">{exams.length}개 시험</span></div>
    {exams.length === 0 ? <p className="exam-note">이어 풀거나 처리할 시험이 없어요.</p> : exams.map((exam) => exam.kind === 'error' ? <article className="pending-card" key={exam.row_key}>
      <div><strong>이 시험을 불러오지 못했어요</strong><p role="alert">{exam.error} 기록은 지우지 않고 보존해요.</p></div>
    </article> : <article className="pending-card" key={exam.row_key}>
      <div><strong>{exam.dataset_titles.join(' · ')}</strong><p>{exam.status === 'submitted' ? '제출 완료 · 채점 대기' : `진행 중 · ${exam.current_position + 1}번 위치 · ${exam.answered_count}/${exam.question_count}문항 응답`}</p><small>마지막 저장: {new Date(exam.saved_at).toLocaleString('ko-KR')}</small></div>
      {exam.status === 'submitted' ? <button disabled={busy} className="secondary-button" onClick={() => onResume(exam.exam_id)}>처리 재개</button> : <UnfinishedExamActions exam={exam} busy={busy} onResume={onResume} onEnd={onEnd} />}
    </article>)}
  </section>;
}
