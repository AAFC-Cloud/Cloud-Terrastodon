use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionSecurityEntry;
use facet::Facet;

/// A security table row that shows the names of every explicit permission.
#[derive(Facet)]
pub(crate) struct AzureDevOpsPipelineSecurityRow {
    pub name: String,
    pub identity: String,
    pub scope: &'static str,
    pub scope_token: String,
    pub allow: String,
    pub deny: String,
}

impl AzureDevOpsPipelineSecurityRow {
    pub fn new(entry: &AzureDevOpsBuildDefinitionSecurityEntry, pipeline_token: &str) -> Self {
        let identity = entry.identity.to_string();
        Self {
            name: entry
                .display_name
                .as_ref()
                .map_or_else(|| identity.clone(), ToString::to_string),
            identity,
            scope: if entry.scope.eq_ignore_ascii_case(pipeline_token) {
                "Pipeline"
            } else {
                "Project"
            },
            scope_token: entry.scope.clone(),
            allow: entry.allow.join(", "),
            deny: entry.deny.join(", "),
        }
    }
}
