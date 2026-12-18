import { useState } from 'react';
import type { Draft, DraftItem, DraftReport, Issue, ItemKey, LearningStage } from '../../bridge/authoring';
import { applyEditorChange, toEditorText } from '../exam/answerText';
import { addItem, changeType, droppedFields, fieldIssue, firstLink, hasItemError, issueMessage, itemChanges, itemIssues, moveItem, moveItemTo, otherSupplementKeys, preservedLinks, removeItem, setLink, setSupplementField, updateItem } from './draft';
import type { ItemChange, ItemKind } from './draft';

// 자료 ID·문항 ID는 앱이 관리하며 화면에 표시하지 않는다(2026-11-27 결정).
function Problem({ issue }: { issue?: Issue }) {
  return issue ? <small className="field-error" role="alert">{issueMessage(issue.code)}</small> : null;
}
function LineField({ label, value, issue, maxLength, onChange }: { label: string; value: string; issue?: Issue; maxLength: number; onChange: (value: string) => void }) {
  return <label className="author-field">{label}<input type="text" value={value} maxLength={maxLength} aria-invalid={!!issue} autoComplete="off" spellCheck={false} onChange={(event) => onChange(event.target.value)} /><Problem issue={issue} /></label>;
}
/** 여러 줄 값은 기존 CR/LF 원문을 보존하는 편집 매핑을 쓴다. */
function TextField({ label, value, issue, maxLength, rows = 3, onChange }: { label: string; value: string; issue?: Issue; maxLength: number; rows?: number; onChange: (value: string) => void }) {
  return <label className="author-field">{label}<textarea rows={rows} value={toEditorText(value)} maxLength={maxLength} aria-invalid={!!issue} onChange={(event) => onChange(applyEditorChange(value, event.target.value))} /><Problem issue={issue} /></label>;
}
export function ListField({ label, values, path, issues, multiline, minimum = 0, maxLength, addLabel, onChange }: { label: string; values: string[]; path: string; issues: readonly Issue[]; multiline?: boolean; minimum?: number; maxLength: number; addLabel: string; onChange: (values: string[]) => void }) {
  const set = (index: number, value: string) => onChange(values.map((old, i) => i === index ? value : old));
  return <fieldset className="author-list"><legend>{label}</legend><Problem issue={fieldIssue(issues, path)} />
    {values.map((value, index) => <div className="author-list-row" key={index}>
      {multiline ? <TextField label={`${label} ${index + 1}`} value={value} rows={2} maxLength={maxLength} issue={fieldIssue(issues, `${path}[${index}]`)} onChange={(next) => set(index, next)} />
        : <LineField label={`${label} ${index + 1}`} value={value} maxLength={maxLength} issue={fieldIssue(issues, `${path}[${index}]`)} onChange={(next) => set(index, next)} />}
      <button type="button" className="secondary-button" disabled={values.length <= minimum} onClick={() => onChange(values.filter((_, i) => i !== index))}>{label} {index + 1} 빼기</button>
    </div>)}
    <button type="button" className="secondary-button" disabled={values.length >= 64} onClick={() => onChange([...values, ''])}>{addLabel}</button>
  </fieldset>;
}
export { LineField, TextField };

const STAGES: { value: LearningStage | ''; label: string }[] = [{ value: '', label: '지정 안 함' }, { value: 'foundation', label: '기초' }, { value: 'understanding', label: '이해' }, { value: 'application', label: '응용' }];
const preview = (text: string) => text.trim() ? text.slice(0, 40) : '(질문 없음)';

/** 같은 자료 안의 문항만 질문으로 골라 연결한다. 파일에 있던 다른 자료 연결은 보존만 한다. */
function LinkEditor({ draft, item, issues, onChange }: { draft: Draft; item: DraftItem; issues: readonly Issue[]; onChange: (draft: Draft) => void }) {
  const link = firstLink(draft, item.id);
  const linkIndex = draft.learning_links.findIndex((candidate) => candidate.item_id === item.id);
  const prerequisites = link?.prerequisites ?? [];
  const stage = link?.stage ?? null;
  const update = (next: ItemKey[], nextStage = stage) => onChange(setLink(draft, item.id, next, nextStage));
  const label = (key: ItemKey) => {
    if (key.dataset_id !== draft.dataset_id) return '다른 자료의 문항 (그대로 보존)';
    const index = draft.items.findIndex((candidate) => candidate.id === key.item_id);
    return index >= 0 ? `${index + 1}번 문항 · ${preview(draft.items[index].question)}` : '지워진 문항';
  };
  const choices = draft.items.filter((candidate) => candidate.id !== item.id && !prerequisites.some((key) => key.dataset_id === draft.dataset_id && key.item_id === candidate.id));
  return <details className="author-section" open={prerequisites.length > 0}>
    <summary>기초 연결 {prerequisites.length > 0 ? `· ${prerequisites.length}개` : '(선택)'}</summary>
    <p className="section-description">이 문항을 풀기 전에 먼저 익힐 기초 문항을 골라요. 출제 순서나 문항 수는 바꾸지 않아요.</p>
    <label className="author-field">학습 단계<select value={stage ?? ''} onChange={(event) => update(prerequisites, (event.target.value || null) as LearningStage | null)}>{STAGES.map((option) => <option key={option.value} value={option.value}>{option.label}</option>)}</select></label>
    <ul className="author-links">{prerequisites.map((key, index) => <li key={`${key.dataset_id}/${key.item_id}/${index}`}><span>{label(key)}</span><Problem issue={fieldIssue(issues, `learning_links[${linkIndex}].prerequisites[${index}]`)} /><button type="button" className="secondary-button" onClick={() => update(prerequisites.filter((_, i) => i !== index))}>연결 빼기</button></li>)}</ul>
    <label className="author-field">기초 문항 추가<select value="" disabled={choices.length === 0} onChange={(event) => { if (event.target.value) update([...prerequisites, { dataset_id: draft.dataset_id, item_id: event.target.value }]); }}><option value="">문항 선택</option>{choices.map((candidate) => <option key={candidate.id} value={candidate.id}>{draft.items.indexOf(candidate) + 1}번 · {preview(candidate.question)}</option>)}</select></label>
  </details>;
}

export function ChangeTags({ change }: { change?: ItemChange }) {
  return <span className="author-change-tags">{change?.added && <span className="author-change-tag added">추가됨</span>}{change?.modified && <span className="author-change-tag modified">수정됨</span>}{change?.moved && <span className="author-change-tag moved">순서 변경</span>}</span>;
}

export function MoveItemControl({ position, total, onMove }: { position: number; total: number; onMove: (position: number) => void }) {
  const [target, setTarget] = useState(String(position));
  const [error, setError] = useState(false);
  function move() {
    const value = Number(target);
    if (!/^\d+$/.test(target) || !Number.isSafeInteger(value) || value < 1 || value > total) { setError(true); return; }
    setError(false); onMove(value);
  }
  return <div className="author-move-control">
    <label className="author-field">이동할 문항 번호<input type="number" min={1} max={total} step={1} value={target} aria-invalid={error} onChange={event => { setTarget(event.target.value); setError(false); }} /></label>
    <button type="button" className="secondary-button" disabled={total <= 1 || target === String(position)} onClick={move}>해당 번호로 이동</button>
    {error && <small className="field-error" role="alert">1~{total} 사이의 정수로 입력해주세요.</small>}
  </div>;
}

function ItemForm({ draft, index, issues, persisted, change, onChange }: { draft: Draft; index: number; issues: readonly Issue[]; persisted: ReadonlySet<string>; change?: ItemChange; onChange: (draft: Draft) => void }) {
  const item = draft.items[index];
  const path = `items[${index}]`;
  const set = (next: DraftItem) => onChange(updateItem(draft, index, next));
  const note = (key: string) => typeof item.supplement[key] === 'string' ? item.supplement[key] as string : '';
  const list = (key: string) => Array.isArray(item.supplement[key]) ? (item.supplement[key] as unknown[]).filter((v): v is string => typeof v === 'string') : [];
  const criteria = item.criteria;
  const others = otherSupplementKeys(item);
  return <section className="author-item" aria-label={`${index + 1}번 문항 편집`}>
    <div className="author-item-heading"><h2>{index + 1}번 문항</h2><ChangeTags change={change}/></div>
    <Problem issue={fieldIssue(issues, `${path}.id`)} />
    <fieldset className="author-type"><legend>유형</legend>
      {(['short_answer', 'descriptive'] as ItemKind[]).map((kind) => <label key={kind}><input type="radio" name={`type-${item.id}`} checked={criteria.type === kind} onChange={() => onChange(changeType(draft, index, kind, persisted))} /> {kind === 'short_answer' ? '단답형 (자동 채점)' : '서술형 (직접 평가)'}</label>)}
      {persisted.has(item.id) && <small>저장된 문항의 유형을 바꾸면 새 문항으로 바뀌고, 기존 문항은 다음 추가 때 출제 목록에서 빠져요. 지난 시험 기록은 그대로예요.</small>}
    </fieldset>
    <TextField label="질문" value={item.question} maxLength={16384} issue={fieldIssue(issues, `${path}.question`)} onChange={(question) => set({ ...item, question })} />
    {criteria.type === 'short_answer' ? <>
      <LineField label="대표 정답" value={criteria.answer} maxLength={4096} issue={fieldIssue(issues, `${path}.answer`)} onChange={(answer) => set({ ...item, criteria: { ...criteria, answer } })} />
      <p className="section-description">정답은 4단어 이하로 써요. 입력한 문자열 그대로 완전 일치로 채점해요.</p>
      <details className="author-section" open={criteria.accepted_answers.length > 0}><summary>허용 표기 (선택)</summary>
        <ListField label="허용 표기" values={criteria.accepted_answers} path={`${path}.accepted_answers`} issues={issues} maxLength={4096} addLabel="허용 표기 추가" onChange={(accepted_answers) => set({ ...item, criteria: { ...criteria, accepted_answers } })} />
      </details>
    </> : <>
      <TextField label="참고 답안" value={criteria.reference_answer} rows={5} maxLength={65536} issue={fieldIssue(issues, `${path}.reference_answer`)} onChange={(reference_answer) => set({ ...item, criteria: { ...criteria, reference_answer } })} />
      <ListField label="핵심 내용" values={criteria.key_points} path={`${path}.key_points`} issues={issues} multiline minimum={1} maxLength={8192} addLabel="핵심 내용 추가" onChange={(key_points) => set({ ...item, criteria: { ...criteria, key_points } })} />
    </>}
    <details className="author-section" open={Object.keys(item.supplement).length > 0}>
      <summary>보충 정보 (선택)</summary>
      <Problem issue={issues.find((issue) => issue.path.startsWith(`${path}.supplement`))} />
      <TextField label="해설" value={note('explanation')} maxLength={65536} onChange={(value) => set(setSupplementField(item, 'explanation', value))} />
      <TextField label="예시" value={note('example')} maxLength={65536} onChange={(value) => set(setSupplementField(item, 'example', value))} />
      <TextField label="주의점" value={note('caution')} maxLength={65536} onChange={(value) => set(setSupplementField(item, 'caution', value))} />
      <LineField label="분류" value={note('category')} maxLength={4096} onChange={(value) => set(setSupplementField(item, 'category', value))} />
      <ListField label="태그" values={list('tags')} path={`${path}.supplement.tags`} issues={issues} maxLength={4096} addLabel="태그 추가" onChange={(values) => set(setSupplementField(item, 'tags', values))} />
      <ListField label="출처 URL" values={list('sources')} path={`${path}.supplement.sources`} issues={issues} maxLength={4096} addLabel="출처 추가" onChange={(values) => set(setSupplementField(item, 'sources', values))} />
      {others.length > 0 && <p className="section-description">그 밖의 보충 정보 {others.length}개(원문 연결 등)는 그대로 보존해요.</p>}
      {item.had_supplement && Object.keys(item.supplement).length === 0 && <p className="section-description">보충 정보를 모두 비웠어요. 다음 추가 때 앱의 보충 정보도 비워져요.</p>}
    </details>
    <LinkEditor draft={draft} item={item} issues={issues} onChange={onChange} />
    <div className="author-item-actions">
      <MoveItemControl key={`${item.id}-${index}`} position={index + 1} total={draft.items.length} onMove={position => onChange(moveItemTo(draft, index, position - 1))}/>
      <button type="button" className="secondary-button" disabled={index === 0} onClick={() => onChange(moveItem(draft, index, -1))}>위로 이동</button>
      <button type="button" className="secondary-button" disabled={index === draft.items.length - 1} onClick={() => onChange(moveItem(draft, index, 1))}>아래로 이동</button>
      <button type="button" className="secondary-button" disabled={draft.items.length <= 1} onClick={() => onChange(removeItem(draft, index))}>문항 삭제</button>
    </div>
  </section>;
}

export function DraftEditor({ draft, report, persisted, baseline = draft, onChange }: { draft: Draft; report: DraftReport | null; persisted: ReadonlySet<string>; baseline?: Draft | null; onChange: (draft: Draft) => void }) {
  const [selected, setSelected] = useState(0);
  const index = Math.min(selected, draft.items.length - 1);
  const issues = report ? [...report.errors, ...report.warnings] : [];
  const preserved = preservedLinks(draft);
  const dropped = droppedFields(draft);
  const changes = itemChanges(draft, baseline);
  function change(next: Draft) {
    if (next.items.length > draft.items.length) setSelected(next.items.length - 1);
    else if (next.items.length < draft.items.length) setSelected(Math.max(0, index - 1));
    else { const moved = next.items.findIndex((item) => item.id === draft.items[index].id); if (moved >= 0 && moved !== index) setSelected(moved); }
    onChange(next);
  }
  return <div className="author-editor">
    <fieldset className="author-dataset"><legend>자료</legend>
      <LineField label="자료명" value={draft.title} maxLength={4096} issue={fieldIssue(issues, 'title')} onChange={(title) => onChange({ ...draft, title })} />
      <Problem issue={fieldIssue(issues, 'dataset_id')} />
      <p className="section-description">추가됨·수정됨·순서 변경 표시는 편집을 시작한 상태 또는 마지막 저장 상태와 비교해요. 저장하면 초기화돼요.</p>
      {preserved > 0 && <p className="section-description">목록에 없는 문항의 기초 연결 {preserved}개는 그대로 보존해요.</p>}
      {dropped > 0 && <p className="section-description">앱이 쓰지 않는 필드 {dropped}개는 저장할 때 빠져요. 원래 파일은 version 폴더 백업에 남아요.</p>}
    </fieldset>
    <div className="author-grid">
      <nav className="author-items" aria-label="문항 목록">
        <ol>{draft.items.map((item, i) => <li key={item.id}><button type="button" className={i === index ? 'author-item-button active' : 'author-item-button'} aria-current={i === index ? 'true' : undefined} onClick={() => setSelected(i)}>
          <span>{i + 1}. {item.criteria.type === 'short_answer' ? '단답' : '서술'}</span><ChangeTags change={changes.get(item.id)}/><span className="author-item-question">{item.question.trim() ? item.question.slice(0, 60) : '(질문을 입력하세요)'}</span>{hasItemError(draft, report, i) && <span className="author-item-error">오류</span>}
        </button></li>)}</ol>
        <div className="author-add"><button type="button" className="secondary-button" disabled={draft.items.length >= 10000} onClick={() => change(addItem(draft, 'short_answer'))}>단답형 추가</button><button type="button" className="secondary-button" disabled={draft.items.length >= 10000} onClick={() => change(addItem(draft, 'descriptive'))}>서술형 추가</button></div>
      </nav>
      {draft.items[index] && <ItemForm draft={draft} index={index} persisted={persisted} change={changes.get(draft.items[index].id)} issues={itemIssues(draft, issues, index)} onChange={change} />}
    </div>
  </div>;
}
