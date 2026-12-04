use crate::AzureDevOpsProjectId;
use arbitrary::Arbitrary;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use url::Url;

/// A team project artifact URI carrying the project's ID.
///
/// The work item process [project reference](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/processes/list?view=azure-devops-rest-7.1#projectreference)
/// returns this value in `url`. Microsoft's [security namespace reference](https://learn.microsoft.com/en-us/azure/devops/organizations/security/namespace-reference?view=azure-devops#project-level-namespaces-and-permissions)
/// shows the `vstfs:///Classification/TeamProject/{id}` form in the Project security token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[facet(proxy = String)]
pub struct AzureDevOpsProjectUri {
    pub project_id: AzureDevOpsProjectId,
}

impl FromStr for AzureDevOpsProjectUri {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        let uri = Url::parse(value)?;
        ensure!(
            uri.scheme() == "vstfs"
                && uri.host().is_none()
                && uri.username().is_empty()
                && uri.password().is_none()
                && uri.port().is_none()
                && uri.query().is_none()
                && uri.fragment().is_none(),
            "Project artifact URIs use the vstfs scheme without an authority, query, or fragment"
        );
        let project_id = uri
            .path()
            .strip_prefix("/Classification/TeamProject/")
            .ok_or_else(|| eyre::eyre!("URI does not identify an Azure DevOps team project"))?
            .parse()?;
        Ok(Self { project_id })
    }
}

impl TryFrom<String> for AzureDevOpsProjectUri {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&AzureDevOpsProjectUri> for String {
    fn from(value: &AzureDevOpsProjectUri) -> Self {
        value.to_string()
    }
}

impl fmt::Display for AzureDevOpsProjectUri {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "vstfs:///Classification/TeamProject/{}",
            self.project_id
        )
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsProjectUri);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsProjectUri);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_artifact_uri_retains_the_typed_project_identity() -> Result<()> {
        let id = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
        let uri = format!("vstfs:///Classification/TeamProject/{id}");
        let project = uri.parse::<AzureDevOpsProjectUri>()?;
        assert_eq!(project.project_id, id.parse::<AzureDevOpsProjectId>()?);
        assert_eq!(project.to_string(), uri);

        for invalid in [
            format!("https://dev.azure.com/example/_apis/projects/{id}"),
            "vstfs:///Classification/TeamProject/not-a-project-id".to_owned(),
            format!("vstfs:///Classification/Node/{id}"),
            format!("vstfs://example/Classification/TeamProject/{id}"),
            format!("{uri}?revision=2"),
            format!("{uri}#fragment"),
        ] {
            assert!(invalid.parse::<AzureDevOpsProjectUri>().is_err());
        }
        Ok(())
    }
}
