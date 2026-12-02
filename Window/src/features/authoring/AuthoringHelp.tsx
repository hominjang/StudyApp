// A deliberately fictional example, independent of local learning materials.
const EXAMPLE_LEARNING = JSON.stringify({
  schema_version: '2.0',
  dataset_id: 'example-math',
  title: '덧셈 연습',
  items: [{ id: 'q-1', type: 'short_answer', question: '1 + 1은?', answer: '2' }],
}, null, 2);

export function AuthoringHelp() {
  return <aside className="author-help" aria-label="자료 형식과 저장 위치 안내">
    <section>
      <h2>JSON이 뭔가요?</h2>
      <p>JSON은 자료를 이름과 값으로 정리해 담는 텍스트 형식이에요. <code>.json</code> 파일 안에서 <code>question</code>은 질문, <code>answer</code>는 정답을 뜻해요.</p>
      <p>예를 들어 “1 + 1은?”이라는 질문과 “2”라는 정답을 하나의 문항으로 담을 수 있어요. 새로 만들기를 이용하면 JSON을 직접 작성하지 않아도 돼요.</p>
      <details><summary>학습 JSON 예시 보기</summary><p>직접 만든 가상 예시예요. JSON 직접 입력에 넣어 편집기로 열 수 있어요.</p><pre><code>{EXAMPLE_LEARNING}</code></pre></details>
    </section>
    <section>
      <h2>자료는 어디에 저장되나요?</h2>
      <p>배포 앱에서는 <code>StudyApp.exe</code>와 같은 폴더의 <code>data</code> 안에 자료별 폴더를 만들어 저장해요.</p>
      <p>예를 들어 앱을 <code>{'C:\StudyApp'}</code>에 풀었다면, 위 예시 JSON은 다음 위치에 저장돼요.</p>
      <pre><code>{'C:\StudyApp\data\example-math\learning.json'}</code></pre>
      <details><summary>저장 폴더 예시 보기</summary><pre><code>{`StudyApp/
  StudyApp.exe
  data/
    example-math/
      learning.json
      supplement.json
      version/`}</code></pre><p><code>learning.json</code>은 질문·정답, <code>supplement.json</code>은 해설 같은 보충 정보예요. 기존 자료를 수정할 때는 <code>version</code>에 수정 전 파일을 백업해요.</p></details>
      <p>예시 경로이며 앱을 둔 폴더에 따라 앞부분이 달라져요. 자료 폴더 이름은 자료 ID를 사용하며 앱에서 새로 만들면 자동으로 정해져요.</p>
    </section>
  </aside>;
}
