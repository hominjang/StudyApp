import { useId, useState } from 'react';
import type { DatasetSummary, ExamCategory } from '../../bridge/desktop';

export type DatasetScope = { datasetId: string; categories: ExamCategory[] | null };

export const categoryKey = (category: ExamCategory) => category.kind === 'named' ? `named:${category.name}` : category.kind;
export function categoryLabel(category: ExamCategory) {
  if (category.kind === 'invalid') return '분류할 수 없음';
  if (category.kind === 'unclassified') return '미분류';
  return ['미분류', '분류할 수 없음'].includes(category.name) ? `${category.name} (지정한 이름)` : category.name;
}

export function DatasetScopeCard({ dataset, scope, onToggleAll, onToggleCategory }: {
  dataset: DatasetSummary;
  scope?: DatasetScope;
  onToggleAll: () => void;
  onToggleCategory: (category: ExamCategory) => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const groupsId = useId();
  const whole = scope?.categories === null;
  const picked = new Set(scope?.categories?.map(categoryKey));
  const hasFields = dataset.categories.some(({ category }) => category.kind === 'named');
  const soleFallback = !hasFields && dataset.categories.length === 1 ? dataset.categories[0].category : null;
  return <div className={`dataset-card${scope ? ' checked' : ''}`}>
    <div className="dataset-card-header">
      <label className="dataset-card-select">
        <input type="checkbox" aria-label={`${dataset.title} 전체 선택`} checked={whole}
          ref={(input) => { if (input) input.indeterminate = !!scope && !whole; }} onChange={onToggleAll} />
        <span className="dataset-card-copy"><strong>{dataset.title}</strong>
          <small>{dataset.question_count}문항 · 오답 대상 {dataset.review_target_count}문항{soleFallback && ` · ${categoryLabel(soleFallback)}`}</small></span>
      </label>
      {hasFields && <button type="button" className="dataset-expand" aria-label={`${dataset.title} 분야 ${expanded ? '접기' : '펼치기'}`}
        aria-expanded={expanded} aria-controls={groupsId} onClick={() => setExpanded(!expanded)}>
        {expanded ? '접기' : '분야'} <span aria-hidden="true">{expanded ? '▴' : '▾'}</span>
      </button>}
    </div>
    {(hasFields || dataset.categories.length > 1) && <ul id={groupsId} className="dataset-categories" hidden={hasFields && !expanded} aria-label={`${dataset.title} 분야별 선택`}>
      {dataset.categories.map(({ category, question_count }) => <li key={categoryKey(category)}>
        <label><input type="checkbox" checked={whole || picked.has(categoryKey(category))} onChange={() => onToggleCategory(category)} />
          <span>{categoryLabel(category)}</span><small>{question_count}문항</small></label>
      </li>)}
    </ul>}
  </div>;
}
