use crate::EntraGroupGetBatchRequest;
use crate::EntraGroupLookup;
use crate::MicrosoftGraphBatchResponse;
use crate::MicrosoftGraphBatchResponseEntryBody;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraGroup;
use cloud_terrastodon_azure_types::EntraGroupId;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Review selected [Graph groups](https://learn.microsoft.com/graph/api/group-get?view=graph-rest-1.0)
/// in first-seen order, retaining individual errors from the batch.
#[derive(Arbitrary, Facet)]
pub struct EntraGroupSelectionRequest {
    pub group_ids: Vec<EntraGroupId>,
    pub authentication: AzureBearerAuthenticationSelection,
}

impl EntraGroupSelectionRequest {
    fn batch(&self) -> EntraGroupGetBatchRequest {
        EntraGroupGetBatchRequest {
            group_ids: self.group_ids.iter().copied().collect(),
            authentication: self.authentication,
        }
    }

    fn ordered(
        &self,
        response: MicrosoftGraphBatchResponse<Arc<EntraGroup>>,
    ) -> eyre::Result<Vec<EntraGroupLookup>> {
        let mut entries: BTreeMap<_, _> = response
            .responses
            .iter()
            .map(|r| (r.id.as_str(), r.as_ref()))
            .collect();
        let mut by_group = BTreeMap::new();
        for (index, id) in self.batch().group_ids.into_iter().enumerate() {
            let key = format!("group-{id}-{index}");
            let entry = entries
                .remove(key.as_str())
                .ok_or_else(|| eyre::eyre!("No batch response for {id}"))?;
            let outcome = match (&entry.body, entry.status) {
                (MicrosoftGraphBatchResponseEntryBody::Success(group), 200..=299) => {
                    eyre::ensure!(group.id == id, "Graph returned a different group for {id}");
                    EntraGroupLookup::Found(Arc::clone(group))
                }
                (_, 404) => EntraGroupLookup::Missing(id),
                (_, 403) => EntraGroupLookup::Denied(id),
                (_, status) => EntraGroupLookup::Failed { id, status },
            };
            by_group.insert(id, outcome);
        }
        eyre::ensure!(
            entries.is_empty() && response.responses.len() == by_group.len(),
            "Unexpected group responses"
        );
        Ok(self
            .group_ids
            .iter()
            .filter_map(|id| by_group.remove(id))
            .collect())
    }
}

impl InvalidatesOwnCacheKey for EntraGroupSelectionRequest {}
impl HasCacheKey for EntraGroupSelectionRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        self.batch().cache_key()
    }
}

impl Operation for EntraGroupSelectionRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<EntraGroupLookup>;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'exec>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'exec, Self::Output>
    where
        Self: 'exec,
        Self::Output: 'exec,
    {
        Box::pin(async move {
            eyre::ensure!(!self.group_ids.is_empty(), "Select at least one group");
            let response = self.batch().responses(&executor).await?;
            self.ordered(response)
        })
    }
}
cloud_terrastodon_registry::register_thing!(EntraGroupSelectionRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraGroupSelectionRequest);
cloud_terrastodon_registry::register_operation!(EntraGroupSelectionRequest);
#[cfg(test)]
mod tests {
    use super::*;
    use crate::MicrosoftGraphBatchResponseEntry;
    use crate::MicrosoftGraphBatchResponseEntryError;
    use arbitrary::Unstructured;
    use cloud_terrastodon_azure_types::uuid::Uuid;

    #[test]
    fn selection_outcomes_survive_reordering_partial_failure_and_retry() -> eyre::Result<()> {
        let mut input = Unstructured::new(&[0; 4096]);
        let mut request = EntraGroupSelectionRequest::arbitrary(&mut input)?;
        request.group_ids = (1..=23)
            .rev()
            .map(|index| EntraGroupId::new(Uuid::from_u128(index)))
            .collect();
        let first = request.group_ids[0];
        request.group_ids.push(first);
        let synthetic = EntraGroup::arbitrary(&mut input)?;
        let responses = |retry: bool, wrong_id: bool| {
            let mut responses = Vec::new();
            for (index, id) in request.batch().group_ids.into_iter().enumerate() {
                let status = match (retry, index) {
                    (false, 0) => 403,
                    (false, 20) => 404,
                    (false, 18) => 503,
                    _ => 200,
                };
                let body = if status == 200 {
                    let mut group = synthetic.clone();
                    if !wrong_id {
                        group.id = id;
                    }
                    MicrosoftGraphBatchResponseEntryBody::Success(Arc::new(group))
                } else {
                    MicrosoftGraphBatchResponseEntryBody::Error {
                        error: MicrosoftGraphBatchResponseEntryError {
                            code: "synthetic".into(),
                            message: String::new(),
                            inner_error: None,
                            details: None,
                        },
                    }
                };
                responses.push(Arc::new(MicrosoftGraphBatchResponseEntry {
                    id: format!("group-{id}-{index}"),
                    status,
                    body,
                    headers: Default::default(),
                }));
            }
            responses.rotate_left(7);
            MicrosoftGraphBatchResponse { responses }
        };
        let first_read = request.ordered(responses(false, false))?;
        assert_eq!(
            first_read
                .iter()
                .map(EntraGroupLookup::id)
                .collect::<Vec<_>>(),
            request.group_ids[..23]
        );
        assert!(matches!(first_read[22], EntraGroupLookup::Denied(_)));
        assert!(matches!(first_read[2], EntraGroupLookup::Missing(_)));
        assert!(matches!(
            first_read[4],
            EntraGroupLookup::Failed { status: 503, .. }
        ));
        assert_eq!(
            first_read
                .iter()
                .filter(|row| row.group().is_some())
                .count(),
            20
        );
        assert!(
            request
                .ordered(responses(true, false))?
                .iter()
                .all(|row| row.group().is_some())
        );
        assert!(request.ordered(responses(true, true)).is_err());
        let mut missing = responses(true, false);
        missing.responses.pop();
        assert!(request.ordered(missing).is_err());
        Ok(())
    }
}
