use super::*;
use crate::learning_format::{resolve_key_links, ItemKey};
use std::collections::HashMap;

impl AssessmentStore {
    pub fn foundation_links(
        &mut self,
        exam: &str,
        position: u32,
    ) -> AppResult<Vec<FoundationLink>> {
        uuid(exam)?;
        let materials = self.materials()?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        let (_, count) = completed_exam(&tx, &self.learner, exam)?;
        if position >= count {
            return Err(AppError::validation("position"));
        }
        let original = load_response(&tx, exam, position)?;
        let from = ItemKey {
            dataset_id: original.dataset,
            item_id: original.item,
        };
        let mut installed = HashMap::new();
        let mut refs = Vec::new();
        for d in materials {
            for i in &d.items {
                installed.insert(
                    ItemKey {
                        dataset_id: d.dataset_id.clone(),
                        item_id: i.id.clone(),
                    },
                    i.question.clone(),
                );
            }
            for link in d.learning_links {
                for to in link.prerequisites {
                    refs.push((
                        ItemKey {
                            dataset_id: d.dataset_id.clone(),
                            item_id: link.item_id.clone(),
                        },
                        to,
                    ));
                }
            }
        }
        let keys = installed.keys().cloned().collect::<Vec<_>>();
        let edges = resolve_key_links(&keys, refs);
        let mut result = Vec::new();
        for link in edges.into_iter().filter(|e| e.from == from) {
            let issue = link.issue.map(|issue| format!("{issue:?}"));
            let p = if issue.is_none() {
                checked_progress(&tx, &self.learner, &link.to.dataset_id, &link.to.item_id)?
            } else {
                progress::Progress::default()
            };
            result.push(FoundationLink {
                question: installed.get(&link.to).cloned(),
                dataset_id: link.to.dataset_id,
                item_id: link.to.item_id,
                issue,
                is_review_target: p.target,
                progress_revision: p.revision,
            });
        }
        tx.commit()?;
        Ok(result)
    }
}
