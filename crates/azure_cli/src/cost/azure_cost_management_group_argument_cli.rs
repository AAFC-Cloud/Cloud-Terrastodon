use cloud_terrastodon_azure::MANAGEMENT_GROUP_ID_PREFIX;
use cloud_terrastodon_azure::ManagementGroupId;
use cloud_terrastodon_azure::NameValidatable;
use cloud_terrastodon_azure::strip_prefix_case_insensitive;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Validated CLI management group selector accepting either a management group name
/// or `/providers/Microsoft.Management/managementGroups/<name>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(proxy = String)]
pub struct AzureCostManagementGroupArgumentCli {
    management_group_id: ManagementGroupId,
}

impl AzureCostManagementGroupArgumentCli {
    #[must_use]
    pub fn into_management_group_id(self) -> ManagementGroupId {
        self.management_group_id
    }
}

impl FromStr for AzureCostManagementGroupArgumentCli {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        let trimmed = value.trim();
        ensure!(!trimmed.is_empty(), "management group ID must not be empty");
        let name =
            strip_prefix_case_insensitive(trimmed, MANAGEMENT_GROUP_ID_PREFIX).unwrap_or(trimmed);
        ManagementGroupId::validate_name(name)?;
        Ok(Self {
            management_group_id: ManagementGroupId::from_name(name),
        })
    }
}

impl TryFrom<String> for AzureCostManagementGroupArgumentCli {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&AzureCostManagementGroupArgumentCli> for String {
    fn from(value: &AzureCostManagementGroupArgumentCli) -> Self {
        value.management_group_id.to_string()
    }
}

impl fmt::Display for AzureCostManagementGroupArgumentCli {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.management_group_id.fmt(f)
    }
}

cloud_terrastodon_registry::register_thing!(AzureCostManagementGroupArgumentCli);
