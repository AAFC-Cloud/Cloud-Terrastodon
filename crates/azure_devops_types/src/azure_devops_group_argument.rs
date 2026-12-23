use crate::AzureDevOpsDescriptor;
use crate::AzureDevOpsGroup;
use arbitrary::Arbitrary;
use eyre::ensure;
use facet::Facet;
use std::str::FromStr;

/// An explicit Azure DevOps Graph group descriptor (`vssgp.*` or `aadgp.*`) or
/// a display name, principal name, or origin ID selector.
///
/// Microsoft documentation:
/// [Graph Groups List (7.1)](https://learn.microsoft.com/en-us/rest/api/azure/devops/graph/groups/list?view=azure-devops-rest-7.1).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(proxy = String)]
#[facet(traits(Clone))]
#[repr(C)]
pub enum AzureDevOpsGroupArgument {
    /// A known Azure DevOps Graph group descriptor (`vssgp.*` or `aadgp.*`).
    Descriptor(AzureDevOpsDescriptor),
    /// A group display name, principal name, or origin ID to resolve against a group list.
    Selector(String),
}

impl AzureDevOpsGroupArgument {
    /// Returns true if this argument matches the supplied group by exact
    /// descriptor or case-insensitive display name, principal name, or origin ID.
    pub fn matches(&self, group: &AzureDevOpsGroup) -> bool {
        match self {
            Self::Descriptor(descriptor) => &group.descriptor == descriptor,
            Self::Selector(selector) => {
                group.display_name.eq_ignore_ascii_case(selector)
                    || group.principal_name.eq_ignore_ascii_case(selector)
                    || group.origin_id.eq_ignore_ascii_case(selector)
                    || group.descriptor.to_string() == *selector
            }
        }
    }

    /// Returns true when this argument matches `group` with exact case.
    pub fn matches_exact(&self, group: &AzureDevOpsGroup) -> bool {
        match self {
            Self::Descriptor(descriptor) => &group.descriptor == descriptor,
            Self::Selector(selector) => {
                group.display_name == *selector
                    || group.principal_name == *selector
                    || group.origin_id == *selector
                    || group.descriptor.to_string() == *selector
            }
        }
    }
}

impl std::fmt::Display for AzureDevOpsGroupArgument {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Descriptor(descriptor) => descriptor.fmt(f),
            Self::Selector(selector) => f.write_str(selector),
        }
    }
}

impl From<AzureDevOpsDescriptor> for AzureDevOpsGroupArgument {
    fn from(descriptor: AzureDevOpsDescriptor) -> Self {
        Self::Descriptor(descriptor)
    }
}

impl From<&AzureDevOpsGroup> for AzureDevOpsGroupArgument {
    fn from(group: &AzureDevOpsGroup) -> Self {
        Self::Descriptor(group.descriptor.clone())
    }
}

impl FromStr for AzureDevOpsGroupArgument {
    type Err = eyre::Report;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        ensure!(
            !trimmed.is_empty(),
            "Azure DevOps group selector cannot be empty"
        );
        if trimmed
            .strip_prefix("vssgp.")
            .is_some_and(|rest| !rest.is_empty())
        {
            return Ok(Self::Descriptor(AzureDevOpsDescriptor::AzureDevOpsGroup(
                trimmed.to_owned(),
            )));
        }
        if trimmed
            .strip_prefix("aadgp.")
            .is_some_and(|rest| !rest.is_empty())
        {
            return Ok(Self::Descriptor(AzureDevOpsDescriptor::EntraGroup(
                trimmed.to_owned(),
            )));
        }
        Ok(Self::Selector(trimmed.to_owned()))
    }
}

impl TryFrom<String> for AzureDevOpsGroupArgument {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<&AzureDevOpsGroupArgument> for String {
    fn from(value: &AzureDevOpsGroupArgument) -> Self {
        value.to_string()
    }
}

impl<'a> Arbitrary<'a> for AzureDevOpsGroupArgument {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        let token = format!("group-{}", u.int_in_range(1_u32..=9999)?);
        Ok(match u.int_in_range(0..=2)? {
            0 => Self::Descriptor(AzureDevOpsDescriptor::AzureDevOpsGroup(format!(
                "vssgp.{token}"
            ))),
            1 => Self::Descriptor(AzureDevOpsDescriptor::EntraGroup(format!("aadgp.{token}"))),
            _ => Self::Selector(format!("Project Collection Administrators {token}")),
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGroupArgument);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsGroupArgument);
cloud_terrastodon_registry::register_from!(AzureDevOpsDescriptor => AzureDevOpsGroupArgument);

#[cfg(test)]
mod tests {
    use super::AzureDevOpsGroupArgument;
    use crate::AzureDevOpsDescriptor;
    use crate::AzureDevOpsGroup;

    fn sample_group() -> AzureDevOpsGroup {
        AzureDevOpsGroup {
            description: "Org admins".to_owned(),
            descriptor: AzureDevOpsDescriptor::AzureDevOpsGroup("vssgp.admin-1".to_owned()),
            display_name: "Project Collection Administrators".to_owned(),
            domain: "vstfs:///Framework/IdentityDomain/example".to_owned(),
            is_cross_project: None,
            is_deleted: None,
            is_global_scope: Some(true),
            is_restricted_visible: None,
            legacy_descriptor: None,
            local_scope_id: None,
            mail_address: None,
            origin: "vsts".to_owned(),
            origin_id: "00000000-0000-0000-0000-000000000001".to_owned(),
            principal_name: "[example]\\Project Collection Administrators".to_owned(),
            scope_id: None,
            scope_name: None,
            scope_type: None,
            securing_host_id: None,
            special_type: None,
            subject_kind: "group".to_owned(),
            url: "https://vssps.dev.azure.com/example/_apis/Graph/Groups/vssgp.admin-1".to_owned(),
        }
    }

    #[test]
    fn parses_group_descriptors_and_name_selectors() -> eyre::Result<()> {
        assert_eq!(
            "vssgp.admin-1".parse::<AzureDevOpsGroupArgument>()?,
            AzureDevOpsGroupArgument::Descriptor(AzureDevOpsDescriptor::AzureDevOpsGroup(
                "vssgp.admin-1".to_owned()
            ))
        );
        assert_eq!(
            "aadgp.entra-1".parse::<AzureDevOpsGroupArgument>()?,
            AzureDevOpsGroupArgument::Descriptor(AzureDevOpsDescriptor::EntraGroup(
                "aadgp.entra-1".to_owned()
            ))
        );
        assert_eq!(
            "Project Collection Administrators".parse::<AzureDevOpsGroupArgument>()?,
            AzureDevOpsGroupArgument::Selector("Project Collection Administrators".to_owned())
        );
        assert!("   ".parse::<AzureDevOpsGroupArgument>().is_err());
        Ok(())
    }

    #[test]
    fn matches_descriptor_display_name_principal_name_and_origin_id() -> eyre::Result<()> {
        let group = sample_group();
        for selector in [
            "vssgp.admin-1",
            "Project Collection Administrators",
            "project collection administrators",
            "[example]\\Project Collection Administrators",
            "00000000-0000-0000-0000-000000000001",
        ] {
            let parsed: AzureDevOpsGroupArgument = selector.parse()?;
            assert!(parsed.matches(&group), "expected {selector:?} to match");
        }
        assert!(
            !"Contributors"
                .parse::<AzureDevOpsGroupArgument>()?
                .matches(&group)
        );
        Ok(())
    }
}
