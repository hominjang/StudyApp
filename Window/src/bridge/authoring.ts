import { invoke } from '@tauri-apps/api/core';
import type { StudyCriteria } from './study';
import type { ImportPreview } from './transfer';

export type ItemKey = { dataset_id: string; item_id: string };
export type LearningStage = 'foundation' | 'understanding' | 'application';
export type LearningLink = { item_id: string; prerequisites: ItemKey[]; stage?: LearningStage | null };
export type JsonObject = Record<string, unknown>;
export type DraftItem = {
  id: string; question: string; criteria: StudyCriteria;
  /** `id`를 뺀 보충 payload. 모르는 자유 필드도 그대로 둔다. */
  supplement: JsonObject;
  /** 시작 근거에 보충 항목이 있었는지. 비우면 id만 있는 항목으로 삭제를 전달한다. */
  had_supplement: boolean;
  extra: JsonObject;
};
export type Draft = {
  base_version: '1.0' | '2.0' | null; dataset_id: string; title: string; items: DraftItem[];
  dataset_metadata: unknown; learning_links: LearningLink[]; extra_learning: JsonObject; extra_supplement: JsonObject;
};
export type Issue = { path: string; code: string };
export type DraftReport = { version: '1.0' | '2.0'; errors: Issue[]; warnings: Issue[] };
export type Opened = { session_id: string; file_name: string; draft: Draft; recovered: RecoveryOutcome | null };
export type RecoveryOutcome = 'completed' | 'not_applied' | 'rolled_back';
export type SaveOutcome = {
  status: 'saved' | 'unchanged'; version: '1.0' | '2.0'; learning_json: string; supplement_json: string | null;
  backups: string[]; warnings: string[]; journal_left: boolean; recovered: RecoveryOutcome | null;
};

export const openFile = () => invoke<Opened | null>('authoring_open_file');
export const exportCopy = (datasetId: string) => invoke<boolean>('authoring_export_copy', { datasetId });
/** 관리 폴더의 자료를 편집 세션으로 연다. */
export const openDataset = (datasetId: string) => invoke<Opened>('authoring_open_dataset', { datasetId });
export const saveDraft = (sessionId: string, draft: Draft) => invoke<SaveOutcome>('authoring_save', { sessionId, draft });
export const readPaste = (learningJson: string, supplementJson: string | null) => invoke<Draft>('authoring_read_paste', { request: { learning_json: learningJson, supplement_json: supplementJson } });
export const validateDraft = (draft: Draft) => invoke<DraftReport>('authoring_validate', { draft });
export const previewDraftSave=(draft:Draft)=>invoke<ImportPreview>('authoring_preview_save',{draft});


/** 자료 학습 카드의 수정: 표시한 파일 해시를 확인한 뒤 관리 JSON을 고친다. */
export type InlineEdit = { expected_hash: string; dataset_id: string; item_id: string; question: string; criteria: StudyCriteria; explanation: string | null };
export type InlineResult = { dataset_id: string; file_changed: boolean; backups: string[] };
export const studyEditItem = (request: InlineEdit) => invoke<InlineResult>('study_edit_item', { request });
