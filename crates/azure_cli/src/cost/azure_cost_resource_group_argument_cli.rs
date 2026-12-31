use cloud_terrastodon_azure::AzureResourceGroupName;
use cloud_terrastodon_azure::Slug;
use eyre::Result;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Validated CLI resource group name argument.
///
/// Enforces Azure resource group naming rules at CLI parse time rather than
/// relying on unchecked transparent deserialization.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(proxy = String)]
pub struct AzureCostResourceGroupArgumentCli {
    resource_group_name: AzureResourceGroupName,
}

impl AzureCostResourceGroupArgumentCli {
    #[must_use]
    pub fn into_resource_group_name(self) -> AzureResourceGroupName {
        self.resource_group_name
    }
}

impl FromStr for AzureCostResourceGroupArgumentCli {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        Ok(Self {
            resource_group_name: AzureResourceGroupName::try_new(value.trim())?,
        })
    }
}

impl TryFrom<String> for AzureCostResourceGroupArgumentCli {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&AzureCostResourceGroupArgumentCli> for String {
    fn from(value: &AzureCostResourceGroupArgumentCli) -> Self {
        value.resource_group_name.to_string()
    }
}

impl fmt::Display for AzureCostResourceGroupArgumentCli {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.resource_group_name.fmt(f)
    }
}

cloud_terrastodon_registry::register_thing!(AzureCostResourceGroupArgumentCli);
