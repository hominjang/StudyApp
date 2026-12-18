import type { Draft, DraftItem, DraftReport, Issue, ItemKey, LearningLink, LearningStage } from '../../bridge/authoring';

/** 새 문항 ID는 `q-` + 소문자 UUID v4(2026-11-27 결정). 삭제한 ID를 다시 쓰지 않는다. 화면에는 표시하지 않는다. */
export const newItemId = (): string => `q-${crypto.randomUUID().toLowerCase()}`;
/** 새 자료 ID는 앱이 `d-` + 소문자 UUID v4로 만든다. 사용자는 정하지 않는다. */
export const newDatasetId = (): string => `d-${crypto.randomUUID().toLowerCase()}`;

export type ItemKind = 'short_answer' | 'descriptive';
export function newItem(kind: ItemKind, id = newItemId()): DraftItem {
  return { id, question: '', criteria: kind === 'short_answer' ? { type: 'short_answer', answer: '', accepted_answers: [] } : { type: 'descriptive', reference_answer: '', key_points: [''] }, supplement: {}, had_supplement: false, extra: {} };
}
export function emptyDraft(): Draft {
  return { base_version: null, dataset_id: newDatasetId(), title: '', items: [newItem('short_answer')], dataset_metadata: null, learning_links: [], extra_learning: {}, extra_supplement: {} };
}

export function updateItem(draft: Draft, index: number, item: DraftItem): Draft {
  return { ...draft, items: draft.items.map((old, i) => i === index ? item : old) };
}
export function addItem(draft: Draft, kind: ItemKind): Draft {
  return { ...draft, items: [...draft.items, newItem(kind)] };
}
export function moveItem(draft: Draft, index: number, delta: number): Draft {
  return moveItemTo(draft, index, index + delta);
}
/** 지정한 위치에 끼워 넣고 사이 문항은 한 칸씩 민다. ID·연결·문항 내용은 바꾸지 않는다. */
export function moveItemTo(draft: Draft, index: number, target: number): Draft {
  if (![index, target].every(value => Number.isInteger(value) && value >= 0 && value < draft.items.length) || index === target) return draft;
  const items = [...draft.items];
  const [item] = items.splice(index, 1);
  items.splice(target, 0, item);
  return { ...draft, items };
}

const structural = (value: unknown): string => JSON.stringify(value, (_key, entry) =>
  entry && typeof entry === 'object' && !Array.isArray(entry)
    ? Object.fromEntries(Object.entries(entry).sort(([a], [b]) => a.localeCompare(b))) : entry);
export type ItemChange = { added: boolean; modified: boolean; moved: boolean };
/** 편집 시작/마지막 저장 상태와 비교한다. 표시 전용이며 JSON에는 저장하지 않는다. */
export function itemChanges(draft: Draft, baseline: Draft | null): Map<string, ItemChange> {
  const previous = new Map(baseline?.items.map((item, index) => [item.id, { item, index }]));
  const groupLinks = (source: Draft | null) => {
    const grouped = new Map<string, LearningLink[]>();
    for (const link of source?.learning_links ?? []) {
      const links = grouped.get(link.item_id) ?? [];
      links.push(link); grouped.set(link.item_id, links);
    }
    return grouped;
  };
  const currentLinks = groupLinks(draft), previousLinks = groupLinks(baseline);
  return new Map(draft.items.map((item, index) => {
    const old = previous.get(item.id);
    return [item.id, { added: !old, moved: !!old && old.index !== index,
      modified: !!old && (structural(item) !== structural(old.item) || structural(currentLinks.get(item.id) ?? []) !== structural(previousLinks.get(item.id) ?? [])) }];
  }));
}
/** 문항 삭제는 그 문항에서 출발하는 연결도 지운다(명시적 변경). 다른 문항의 연결은 그대로 두고 검증이 알려 준다. */
export function removeItem(draft: Draft, index: number): Draft {
  const id = draft.items[index]?.id;
  return { ...draft, items: draft.items.filter((_, i) => i !== index), learning_links: draft.learning_links.filter((link) => link.item_id !== id) };
}
/**
 * 저장했거나 열어 온 문항의 유형을 바꾸면 새 ID를 쓴다. 질문과 보충 내용은 새 문항으로 옮기고
 * 연결의 출발·같은 자료 안 대상도 새 ID로 바꾼다. 기존 문항은 가져오기 때 비활성화된다.
 */
export function changeType(draft: Draft, index: number, kind: ItemKind, persisted: ReadonlySet<string>): Draft {
  const old = draft.items[index];
  if (!old || old.criteria.type === kind) return draft;
  const id = persisted.has(old.id) ? newItemId() : old.id;
  const item: DraftItem = { ...newItem(kind, id), question: old.question, supplement: old.supplement, had_supplement: id === old.id && old.had_supplement };
  const retarget = (key: ItemKey): ItemKey => key.dataset_id === draft.dataset_id && key.item_id === old.id ? { ...key, item_id: id } : key;
  const learning_links = draft.learning_links.map((link) => ({ ...link, item_id: link.item_id === old.id ? id : link.item_id, prerequisites: link.prerequisites.map(retarget) }));
  return { ...updateItem(draft, index, item), learning_links };
}

/** 문항의 첫 연결 기록만 편집한다. 같은 문항의 다른 기록은 그대로 둔다. */
export function firstLink(draft: Draft, itemId: string): LearningLink | null {
  return draft.learning_links.find((link) => link.item_id === itemId) ?? null;
}
export function setLink(draft: Draft, itemId: string, prerequisites: ItemKey[], stage: LearningStage | null): Draft {
  const index = draft.learning_links.findIndex((link) => link.item_id === itemId);
  const empty = prerequisites.length === 0 && !stage;
  if (index < 0) return empty ? draft : { ...draft, learning_links: [...draft.learning_links, { item_id: itemId, prerequisites, stage }] };
  if (empty) return { ...draft, learning_links: draft.learning_links.filter((_, i) => i !== index) };
  return { ...draft, learning_links: draft.learning_links.map((link, i) => i === index ? { ...link, prerequisites, stage } : link) };
}
/** 출발 문항이 목록에 없는(비활성) 연결. 화면에 넣지 않고 그대로 다시 쓴다. */
export function preservedLinks(draft: Draft): number {
  const ids = new Set(draft.items.map((item) => item.id));
  return draft.learning_links.filter((link) => !ids.has(link.item_id)).length;
}
/** 2.0에 없는 미사용 필드 수. 저장할 때 빠진다. */
export function droppedFields(draft: Draft): number {
  return Object.keys(draft.extra_learning).length + Object.keys(draft.extra_supplement).length
    + draft.items.reduce((sum, item) => sum + Object.keys(item.extra).length, 0);
}

export function setSupplementField(item: DraftItem, key: string, value: string | string[]): DraftItem {
  const supplement = { ...item.supplement };
  if ((Array.isArray(value) && value.length === 0) || value === '') delete supplement[key];
  else supplement[key] = value;
  return { ...item, supplement };
}
export const KNOWN_SUPPLEMENT = ['explanation', 'example', 'caution', 'category', 'tags', 'sources'];
export function otherSupplementKeys(item: DraftItem): string[] {
  return Object.keys(item.supplement).filter((key) => !KNOWN_SUPPLEMENT.includes(key));
}

/** 해당 문항의 오류와, 그 문항에서 출발하는 연결의 오류. */
export function itemIssues(draft: Draft, issues: readonly Issue[], index: number): Issue[] {
  const id = draft.items[index]?.id;
  const links = new Set(draft.learning_links.flatMap((link, k) => link.item_id === id ? [`learning_links[${k}]`] : []));
  return issues.filter((issue) => issue.path === `items[${index}]` || issue.path.startsWith(`items[${index}].`) || [...links].some((prefix) => issue.path.startsWith(prefix)));
}
export function fieldIssue(issues: readonly Issue[], path: string): Issue | undefined {
  return issues.find((issue) => issue.path === path);
}
export function hasItemError(draft: Draft, report: DraftReport | null, index: number): boolean {
  return !!report && itemIssues(draft, report.errors, index).length > 0;
}

const MESSAGES: Record<string, string> = {
  required: '값을 입력해주세요.', too_long: '너무 길어요.', too_many: '항목이 너무 많아요.',
  line_break: '줄바꿈을 넣을 수 없어요.', edge_whitespace: '앞뒤 공백을 지워주세요.', too_many_words: '4단어 이하로 줄여주세요.',
  invalid_id: '소문자 영문·숫자와 사이의 하이픈만, 1~64자로 입력해주세요.', duplicate_id: '같은 ID가 이미 있어요.',
  invalid_type: '형식이 올바르지 않아요.', dropped_field: '앱이 쓰지 않는 필드예요. 저장할 때 빠져요(원본은 백업에 남아요).', self_reference: '자기 자신을 기초 문항으로 연결할 수 없어요.',
  missing_target: '목록에 없는 문항이에요. 연결을 지우거나 문항을 확인해주세요.', format: '생성한 자료가 가져오기 형식 검사를 통과하지 못했어요.',
};
export const issueMessage = (code: string): string => MESSAGES[code] ?? '확인이 필요해요.';

const FIELDS: Record<string, string> = {
  id: '문항 정보', question: '질문', answer: '대표 정답', accepted_answers: '허용 표기', reference_answer: '참고 답안', key_points: '핵심 내용',
  extra: '등록되지 않는 필드', supplement: '보충 정보',
};
/** 오류 목록의 위치 설명. 실제 값은 넣지 않는다. */
export function describePath(draft: Draft, path: string): string {
  if (path === 'dataset_id') return '자료 정보';
  if (path === 'title') return '자료명';
  if (path === 'items') return '문항 목록';
  if (path === 'extra_learning' || path === 'extra_supplement') return '자료 파일의 등록되지 않는 필드';
  if (path === 'dataset_metadata') return '자료 메타데이터';
  const item = /^items\[(\d+)\](?:\.([a-z_]+))?(?:\[(\d+)\])?/.exec(path);
  if (item) {
    const field = item[2] ? FIELDS[item[2]] ?? item[2] : '';
    return `${Number(item[1]) + 1}번 문항${field ? ` · ${field}` : ''}${item[3] ? ` ${Number(item[3]) + 1}` : ''}`;
  }
  const link = /^learning_links\[(\d+)\]/.exec(path);
  if (link) {
    const source = draft.learning_links[Number(link[1])]?.item_id;
    const index = draft.items.findIndex((candidate) => candidate.id === source);
    return index >= 0 ? `${index + 1}번 문항 · 기초 연결` : '보존 중인 기초 연결';
  }
  return '자료';
}
