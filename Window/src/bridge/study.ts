import { invoke } from '@tauri-apps/api/core';
import type { ExamCategory } from './desktop';
export type StudyCriteria = { type: 'short_answer'; answer: string; accepted_answers: string[] }
  | { type: 'descriptive'; reference_answer: string; key_points: string[] };
export type StudyItem = { material_hash: string; dataset_id: string; item_id: string; dataset_revision: number; dataset_title: string; question: string; criteria: StudyCriteria; explanation: string | null };
export type StudyPage = { total: number; offset: number; limit: number; items: StudyItem[] };
export const browseStudyMaterials = (datasetId: string | null, search: string, offset: number, category: ExamCategory | null = null) => invoke<StudyPage>('browse_study_materials', {
  request: { dataset_id: datasetId, category, search, offset, limit: 20 },
});

export async function getStudyItem(datasetId: string, itemId: string): Promise<StudyItem> {
  const page = await invoke<StudyPage>('browse_study_materials', {
    request: { dataset_id: datasetId, item_id: itemId, search: '', offset: 0, limit: 1 },
  });
  const item = page.items[0];
  if (!item || item.dataset_id !== datasetId || item.item_id !== itemId) {
    throw new Error('현재 관리 자료에서 이 문항을 찾을 수 없어요.');
  }
  return item;
}
