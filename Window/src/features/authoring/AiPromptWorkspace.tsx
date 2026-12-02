import { useState } from 'react';
import { AI_PROMPT } from './aiPrompt';

export function AiPromptWorkspace() {
  const [notice, setNotice] = useState<string | null>(null);
  const [showPrompt, setShowPrompt] = useState(false);
  async function copyPrompt() {
    try {
      await navigator.clipboard.writeText(AI_PROMPT);
      setNotice('프롬프트를 복사했어요. 사용할 AI에 원문과 함께 붙여 넣으세요.');
    } catch {
      setShowPrompt(true);
      setNotice('자동으로 복사하지 못했어요. 아래 프롬프트를 직접 선택해 복사하세요.');
    }
  }
  return <>
    <div className="page-heading"><div className="eyebrow">CREATE WITH AI</div><h1>AI로 문항 초안 만들기</h1><p>원문을 질문과 답으로 바꾸는 프롬프트를 준비했어요.</p></div>
    <section className="author-start ai-prompt-workspace" aria-label="AI 문항 초안 안내">
      <p>AI로 문항 초안을 만들 수 있어요. 앱이 원문이나 결과를 외부로 보내지는 않아요.</p>
      <ol className="ai-prompt-steps">
        <li>아래 프롬프트를 복사하세요.</li>
        <li>사용할 AI 도구에 프롬프트와 학습할 원문을 직접 전달하세요.</li>
        <li>생성한 질문·정답·해설이 원문과 맞는지 검토하세요.</li>
        <li>자료 작성·편집의 JSON 직접 입력 또는 JSON 불러오기에서 열고 검토한 뒤 저장하세요.</li>
      </ol>
      <button className="secondary-button" onClick={copyPrompt}>AI 프롬프트 복사</button>
      {notice && <p role="status" className="setup-notice">{notice}</p>}
      <details open={showPrompt} onToggle={e => setShowPrompt(e.currentTarget.open)}><summary>프롬프트 보기</summary><label className="author-field">AI 프롬프트<textarea readOnly rows={16} spellCheck={false} value={AI_PROMPT} /></label></details>
    </section>
  </>;
}
