use crate::AzureDevOpsBuildId;
use crate::AzureDevOpsBuildLogId;
use arbitrary::Arbitrary;
use facet::Facet;
use std::sync::Arc;

/// The plain-text log from one Azure DevOps build, with original line endings and escape sequences.
/// [Azure DevOps Build Log API 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/builds/get-build-log?view=azure-devops-rest-7.1)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
pub struct AzureDevOpsBuildLog {
    pub build_id: AzureDevOpsBuildId,
    pub id: AzureDevOpsBuildLogId,
    /// A build can log sensitive application or infrastructure details.
    #[facet(sensitive)]
    pub text: Arc<String>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildLog);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildLog);
