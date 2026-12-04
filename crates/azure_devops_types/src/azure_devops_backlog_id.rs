use arbitrary::Arbitrary;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt::Display;
use std::fmt::Formatter;
use std::str::FromStr;

/// Identifier of a team's [backlog level](https://learn.microsoft.com/en-us/rest/api/azure/devops/work/backlogs/list?view=azure-devops-rest-7.1#backloglevelconfiguration).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(proxy = String)]
pub struct AzureDevOpsBacklogId(String);

impl AzureDevOpsBacklogId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for AzureDevOpsBacklogId {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self> {
        ensure!(
            !value.trim().is_empty() && !matches!(value.as_str(), "." | ".."),
            "Expected an Azure DevOps backlog ID"
        );
        Ok(Self(value))
    }
}

impl From<&AzureDevOpsBacklogId> for String {
    fn from(value: &AzureDevOpsBacklogId) -> Self {
        value.0.clone()
    }
}

impl FromStr for AzureDevOpsBacklogId {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        Self::try_from(value.to_owned())
    }
}

impl Display for AzureDevOpsBacklogId {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<'a> Arbitrary<'a> for AzureDevOpsBacklogId {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self(format!("Synthetic.Backlog{}", u.arbitrary::<u16>()?)))
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBacklogId);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBacklogId);
