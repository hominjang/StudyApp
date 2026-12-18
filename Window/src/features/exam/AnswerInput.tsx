import { useRef, useState } from 'react';
import type { KeyboardEvent, RefCallback } from 'react';
import { applyEditorChange, needsMultilineEditor, toEditorText } from './answerText';
import { isUnanswered } from './rules';

type AnswerField = HTMLInputElement | HTMLTextAreaElement;

export function AnswerInput({ initialValue, value, disabled, onChange, onAdvance, inputRef, mode = 'short_answer' }: {
  initialValue: string; value: string; disabled: boolean; onChange: (value: string) => void; mode?: 'short_answer' | 'descriptive';
  onAdvance: (value: string) => void; inputRef?: RefCallback<AnswerField>;
}) {
  // 편집 중 줄바꿈을 지워도 DOM 종류를 바꾸지 않아 포커스와 한글 조합을 유지한다.
  const [multiline] = useState(() => mode === 'descriptive' || needsMultilineEditor(initialValue));
  const composing = useRef(false);
  const descriptive = mode === 'descriptive';

  function advanceOnKey(event: KeyboardEvent<AnswerField>) {
    if (disabled || event.defaultPrevented || event.key !== 'Enter') return;
    // 조합이 먼저 끝나 isComposing이 꺼진 확정 키도 IME 코드로 구분한다.
    if (composing.current || event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229) return;
    // 이동 후에도 같은 키를 누른 상태라면 새 답안에 줄바꿈을 넣거나 다시 이동하지 않는다.
    if (event.repeat) { event.preventDefault(); return; }
    if (event.ctrlKey !== descriptive || event.shiftKey || event.altKey || event.metaKey) return;
    event.preventDefault();
    const text = multiline ? applyEditorChange(value, event.currentTarget.value) : event.currentTarget.value;
    if (!isUnanswered(text)) onAdvance(text);
  }

  const shared = { id: 'exam-answer', className: 'answer-input', 'aria-label': '내 답변', disabled,
    'aria-keyshortcuts': descriptive ? 'Control+Enter' : 'Enter', ref: inputRef,
    onKeyDown: advanceOnKey,
    onCompositionStart: () => { composing.current = true; },
    onCompositionEnd: () => { composing.current = false; },
    onBlur: () => { composing.current = false; },
    autoComplete: 'off', autoCorrect: 'off', autoCapitalize: 'off', spellCheck: false,
    placeholder: descriptive ? '내 말로 설명해주세요' : '단어나 짧은 문장으로 답해주세요' };
  if (!multiline) return <input {...shared} type="text" value={value} onChange={(event) => onChange(event.target.value)} />;
  return <>
    <textarea {...shared} rows={4} aria-describedby={mode === 'descriptive' ? undefined : 'restored-answer-note'} value={toEditorText(value)} onChange={(event) => {
      const next = applyEditorChange(value, event.target.value);
      if (next !== value) onChange(next);
    }} />
    {mode !== 'descriptive' && <p id="restored-answer-note" className="exam-note">이전에 저장한 여러 줄 답변을 복원했어요. 줄바꿈도 채점에 반영되며, 수정하지 않으면 저장한 원문 그대로 제출돼요.</p>}
  </>;
}
