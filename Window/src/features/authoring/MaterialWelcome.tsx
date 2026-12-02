export function MaterialWelcome({disabled,onCreate,onOpenFile,onAi}:{disabled:boolean;onCreate:()=>void;onOpenFile:()=>void;onAi:()=>void}) {
  return <section className="material-welcome" aria-labelledby="welcome-materials-title">
    <div className="eyebrow">START YOUR LEARNING</div><h1 id="welcome-materials-title">먼저 학습할 자료를 준비해볼까요?</h1>
    <p>아직 학습 자료가 없어요. 질문과 답을 직접 만들거나, 가지고 있는 JSON 파일을 불러오면 바로 학습하고 시험을 볼 수 있어요.</p>
    <div className="material-welcome-actions">
      <button className="author-entry" disabled={disabled} onClick={onCreate}><strong>새로 만들기</strong><span>질문과 정답을 직접 입력해요. JSON을 몰라도 괜찮아요.</span></button>
      <button className="author-entry" disabled={disabled} onClick={onOpenFile}><strong>JSON 불러오기</strong><span>이미 준비한 자료 파일을 열어 확인하고 저장해요.</span></button>
    </div>
    <p>원문만 가지고 있나요? <button className="welcome-ai-link" disabled={disabled} onClick={onAi}>AI로 문항 초안 만드는 방법 보기</button></p>
  </section>;
}
