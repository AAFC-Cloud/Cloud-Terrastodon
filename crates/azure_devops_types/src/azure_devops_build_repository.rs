use crate::AzureDevOpsBuildRepositoryId;
use crate::AzureDevOpsBuildRepositoryName;
use crate::AzureDevOpsBuildRepositoryType;
use crate::AzureDevOpsBuildRepositoryUrl;
use crate::AzureDevOpsRepoId;
use arbitrary::Arbitrary;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;

/// A source-provider repository used by a build definition.
///
/// Microsoft documentation: [schema](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/definitions/get?view=azure-devops-rest-7.1#buildrepository).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBuildRepository {
    pub id: AzureDevOpsBuildRepositoryId,
    /// Build snapshots can omit the repository's friendly name.
    pub name: Option<AzureDevOpsBuildRepositoryName>,
    pub r#type: AzureDevOpsBuildRepositoryType,
    /// Build snapshots can omit the provider URL while retaining the repository ID.
    pub url: Option<AzureDevOpsBuildRepositoryUrl>,
    /// Provider-specific branch spelling; absent when the provider has no branch.
    pub default_branch: Option<String>,
    pub checkout_submodules: Option<bool>,
    /// The API represents this setting as text rather than a boolean.
    pub clean: Option<String>,
    pub root_folder: Option<String>,
    /// An open dictionary of provider-specific settings.
    pub properties: Option<BTreeMap<String, String>>,
}

impl AzureDevOpsBuildRepository {
    /// Returns the Azure Repos Git identity usable by the Git Items/Refs APIs.
    pub fn azure_repos_id(&self) -> Result<AzureDevOpsRepoId> {
        ensure!(
            self.r#type.as_str().eq_ignore_ascii_case("TfsGit"),
            "This pipeline uses the {} provider; Azure Repos Git is required",
            self.r#type
        );
        self.id
            .as_str()
            .parse()
            .wrap_err("Invalid Azure Repos repository ID")
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildRepository);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildRepository);
