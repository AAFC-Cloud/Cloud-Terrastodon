use crate::subscription_filter::SubscriptionFilter;
use cloud_terrastodon_azure::AzureResourceGroup;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor as Executor;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeSet;
use std::sync::Arc;

pub(crate) type RecipientPolicy =
    Arc<dyn Fn(&Executor) -> Result<BTreeSet<SubscriptionId>> + Send + Sync>;

/// Retain this object for later retrieval. It has no public constructor,
/// serialization, unrestricted iterator or diagnostic rendering.
pub struct SubscriptionRelease {
    filter: SubscriptionFilter,
    policy: RecipientPolicy,
    rows: Vec<Arc<AzureResourceGroup>>,
}

impl SubscriptionRelease {
    pub(crate) fn seal(
        filter: SubscriptionFilter,
        policy: RecipientPolicy,
        rows: &[Arc<AzureResourceGroup>],
        lineage: &ValueProvenance,
    ) -> Result<Self> {
        ensure!(
            lineage.lineage().all(|value| value.disclosure
                == cloud_terrastodon_execution::DisclosurePolicy::ModelVisible
                && !value.predicate_tainted
                && value.resources.is_empty()),
            "Protected inventory withheld"
        );
        let mut selected = Vec::new();
        for row in rows {
            ensure!(
                row.id.resource_group_name == row.name && !row.id.subscription_id.is_nil(),
                "Protected inventory unavailable"
            );
            if filter.contains(&row.id.subscription_id) {
                selected.push(row.clone());
            }
        }
        Ok(Self {
            filter,
            policy,
            rows: selected,
        })
    }

    /// All visible limits, counts and projections start here. The host supplies
    /// the actual destination's executor, even for a cache or history lookup.
    pub fn page(
        &self,
        recipient: &Executor,
        offset: usize,
        limit: usize,
    ) -> Result<&[Arc<AzureResourceGroup>]> {
        recipient.cancellation().bail_if_cancelled()?;
        let allowed = (self.policy)(recipient)?;
        ensure!(
            self.filter.covered_by(&allowed),
            "Protected inventory withheld"
        );
        let start = offset.min(self.rows.len());
        let page = &self.rows[start..start.saturating_add(limit).min(self.rows.len())];
        ensure!(
            page.iter()
                .all(|row| self.filter.contains(&row.id.subscription_id)
                    && allowed.contains(&row.id.subscription_id)),
            "Protected inventory withheld"
        );
        Ok(page)
    }
}
