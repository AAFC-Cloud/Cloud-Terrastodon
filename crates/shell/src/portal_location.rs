use crate::PortalTenantHint;
use cloud_terrastodon_azure::AzureResourceGroupId;
use cloud_terrastodon_azure::PercentDecodeExt;
use cloud_terrastodon_azure::PercentEncodeExt;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemId;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use url::Url;

/// An HTTPS resource identity. This carries no credentials or account selection.
/// Server collections must additionally match a configured organization before a read.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Facet)]
#[repr(u8)]
pub enum PortalLocation {
    WorkItem {
        organization: AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectArgument<'static>,
        id: AzureDevOpsWorkItemId,
    },
    ResourceGroup {
        resource_group: AzureResourceGroupId,
        tenant: Option<PortalTenantHint>,
    },
}

fn segment(raw: &str) -> Result<String> {
    let decoded = raw.percent_decode()?;
    ensure!(
        !matches!(decoded.as_ref(), "" | "." | "..")
            && !decoded.contains(['/', '\\', '?', '#'])
            && !decoded.contains(char::is_control),
        "Invalid resource path segment"
    );
    Ok(decoded.into_owned())
}

impl PortalLocation {
    pub(crate) fn validate_organization(organization: &AzureDevOpsOrganizationUrl) -> Result<()> {
        let url = Url::parse(&organization.to_string())?;
        ensure!(
            url.scheme() == "https",
            "Only HTTPS organizations are supported"
        );
        if organization.collection_name().is_none() {
            ensure!(url.port().is_none(), "Unexpected cloud service port");
        } else {
            let host = url.host_str().ok_or_else(|| eyre!("Missing Server host"))?;
            ensure!(
                !host.contains("dev.azure.com")
                    && !host.contains("portal.azure.com")
                    && !host.contains("visualstudio.com"),
                "Unrecognized cloud service host"
            );
        }
        Ok(())
    }
}

impl FromStr for PortalLocation {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        ensure!(
            !value.contains(['\\', '?']) && !value.contains(char::is_control),
            "Expected a portal link without query parameters"
        );
        let (scheme, remainder) = value
            .split_once("://")
            .ok_or_else(|| eyre!("Expected HTTPS"))?;
        ensure!(
            scheme.eq_ignore_ascii_case("https"),
            "Only HTTPS portal links are supported"
        );
        let (authority, path) = remainder
            .split_once('/')
            .ok_or_else(|| eyre!("Missing portal path"))?;
        ensure!(
            !authority.is_empty()
                && !authority.contains(['@', '%', '#'])
                && !authority.contains(char::is_whitespace),
            "Invalid portal authority or embedded credentials"
        );
        let url = Url::parse(value)?;
        ensure!(
            url.username().is_empty() && url.password().is_none() && url.query().is_none(),
            "Credentials and queries are forbidden"
        );
        if url.host_str() == Some("portal.azure.com") {
            ensure!(
                url.port().is_none() && path.starts_with('#'),
                "Expected an Azure portal fragment"
            );
            let fragment = &path[1..];
            let (tenant, route) = if let Some(hint) = fragment.strip_prefix('@') {
                let (hint, route) = hint
                    .split_once('/')
                    .ok_or_else(|| eyre!("Missing resource path"))?;
                (Some(segment(hint)?.parse()?), route)
            } else {
                (None, fragment.strip_prefix('/').unwrap_or(fragment))
            };
            let parts = route.split('/').map(segment).collect::<Result<Vec<_>>>()?;
            let [resource, subscriptions, subscription, groups, group, blade] = parts.as_slice()
            else {
                bail!("Expected an Azure resource group overview");
            };
            ensure!(
                resource == "resource"
                    && subscriptions.eq_ignore_ascii_case("subscriptions")
                    && groups.eq_ignore_ascii_case("resourceGroups")
                    && blade.eq_ignore_ascii_case("overview"),
                "Only the resource group overview is supported"
            );
            let resource_group =
                format!("/subscriptions/{subscription}/resourceGroups/{group}").parse()?;
            return Ok(Self::ResourceGroup {
                resource_group,
                tenant,
            });
        }
        ensure!(
            url.fragment().is_none(),
            "Unexpected fragment in work item URL"
        );
        let parts: Vec<_> = path.split('/').collect();
        let [scope @ .., project, "_workitems", "edit", id] = parts.as_slice() else {
            bail!("Expected a supported Azure portal or DevOps work item link");
        };
        for part in scope {
            segment(part)?;
        }
        let organization = format!("https://{authority}/{}", scope.join("/")).parse()?;
        Self::validate_organization(&organization)?;
        let project = segment(project)?.parse()?;
        let id = segment(id)?.parse()?;
        Ok(Self::WorkItem {
            organization,
            project,
            id,
        })
    }
}

impl fmt::Display for PortalLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WorkItem {
                organization,
                project,
                id,
            } => write!(
                f,
                "{}/{}/_workitems/edit/{id}",
                organization.to_string().trim_end_matches('/'),
                project.to_string().percent_encode()
            ),
            Self::ResourceGroup {
                resource_group,
                tenant,
            } => {
                f.write_str("https://portal.azure.com/#")?;
                if let Some(hint) = tenant {
                    write!(f, "@{hint}/")?;
                }
                write!(
                    f,
                    "resource/subscriptions/{}/resourceGroups/{}/overview",
                    resource_group.subscription_id,
                    resource_group
                        .resource_group_name
                        .to_string()
                        .percent_encode()
                )
            }
        }
    }
}
