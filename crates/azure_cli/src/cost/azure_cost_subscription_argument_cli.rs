use cloud_terrastodon_azure::SUBSCRIPTION_ID_PREFIX;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_azure::strip_prefix_case_insensitive;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Validated CLI subscription selector accepting a GUID or `/subscriptions/<guid>` path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(proxy = String)]
pub struct AzureCostSubscriptionArgumentCli {
    subscription_id: SubscriptionId,
}

impl AzureCostSubscriptionArgumentCli {
    #[must_use]
    pub const fn into_subscription_id(self) -> SubscriptionId {
        self.subscription_id
    }
}

impl FromStr for AzureCostSubscriptionArgumentCli {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        let trimmed = value.trim();
        ensure!(!trimmed.is_empty(), "subscription ID must not be empty");
        let candidate =
            strip_prefix_case_insensitive(trimmed, SUBSCRIPTION_ID_PREFIX).unwrap_or(trimmed);
        Ok(Self {
            subscription_id: candidate.parse()?,
        })
    }
}

impl TryFrom<String> for AzureCostSubscriptionArgumentCli {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&AzureCostSubscriptionArgumentCli> for String {
    fn from(value: &AzureCostSubscriptionArgumentCli) -> Self {
        value.subscription_id.to_string()
    }
}

impl fmt::Display for AzureCostSubscriptionArgumentCli {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.subscription_id.fmt(f)
    }
}

cloud_terrastodon_registry::register_thing!(AzureCostSubscriptionArgumentCli);
