import { invoke } from '@tauri-apps/api/core';
export type ImportPreview = {
  token: string; dataset_id: string; title: string; schema_version: string; db_version: 1 | 2;
  existing: boolean; changed: boolean; question_count: number; added: number; modified: number; deactivated: number;
};
export type ImportResult = { dataset_id: string; changed: boolean; question_count: number };
export const previewImport = (learningJson: string, supplementJson: string | null) => invoke<ImportPreview>('preview_import', { request: { learning_json: learningJson, supplement_json: supplementJson } });
export const applyImport = (token: string) => invoke<ImportResult>('apply_import', { token });
export type SelectedImportFile = { name: string; content: string };
export const chooseImportFile = (kind: 'learning' | 'supplement') => invoke<SelectedImportFile | null>('choose_import_file', { kind });
// Directly authored synthetic forms, with no source/user data.
/** 교환 2.0 양식 하나에 단답형·서술형 예시를 함께 담는다(저장소는 항상 최신). */
export function learningTemplate() {
  const items = [
    { type: 'short_answer', id: 'q-1', question: '질문을 입력하세요.', answer: '정답', accepted_answers: [] },
    { type: 'descriptive', id: 'q-2', question: '설명할 질문을 입력하세요.', reference_answer: '참고 답안을 입력하세요.', key_points: ['핵심 내용을 입력하세요.'] },
  ];
  return JSON.stringify({ schema_version: '2.0', dataset_id: 'my-study', title: '내 학습 자료', items }, null, 2) + '\n';
}
