use crate::AzureDevOpsBuildDefinitionId;
use crate::AzureDevOpsBuildDefinitionName;
use crate::AzureDevOpsBuildDefinitionQueueStatus;
use crate::AzureDevOpsBuildDefinitionType;
use crate::AzureDevOpsBuildDefinitionUri;
use crate::AzureDevOpsBuildDefinitionUrl;
use crate::AzureDevOpsBuildFolderPath;
use crate::AzureDevOpsProjectReference;
use arbitrary::Arbitrary;
use facet::Facet;
use jiff::Timestamp;

/// A possibly shallow definition reference embedded in a build response.
///
/// An omitted path must not be used to establish that a build folder is empty.
///
/// Microsoft documentation: [DefinitionReference](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/builds/list?view=azure-devops-rest-7.1#definitionreference).
/// In `Definitions - List` responses with `includeLatestBuilds`, embedded builds
/// can include the `drafts` property documented on
/// [BuildDefinitionReference](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/definitions/list?view=azure-devops-rest-7.1#builddefinitionreference).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBuildDefinitionSummary {
    pub id: AzureDevOpsBuildDefinitionId,
    pub name: Option<AzureDevOpsBuildDefinitionName>,
    pub path: Option<AzureDevOpsBuildFolderPath>,
    pub uri: Option<AzureDevOpsBuildDefinitionUri>,
    pub created_date: Option<Timestamp>,
    pub revision: Option<i32>,
    /// Draft definitions associated with this definition.
    #[facet(skip_serializing_if = Option::is_none)]
    pub drafts: Option<Vec<AzureDevOpsBuildDefinitionSummary>>,
    /// The original definition when this is a draft.
    #[facet(skip_serializing_if = Option::is_none)]
    pub draft_of: Option<Box<AzureDevOpsBuildDefinitionSummary>>,
    pub queue_status: Option<AzureDevOpsBuildDefinitionQueueStatus>,
    pub r#type: Option<AzureDevOpsBuildDefinitionType>,
    pub url: Option<AzureDevOpsBuildDefinitionUrl>,
    pub project: Option<AzureDevOpsProjectReference>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionSummary);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildDefinitionSummary);

#[cfg(test)]
mod tests {
    use super::AzureDevOpsBuildDefinitionSummary;
    use eyre::Result;

    #[test]
    fn latest_build_definition_can_include_drafts() -> Result<()> {
        let definition: AzureDevOpsBuildDefinitionSummary =
            facet_json::from_str(r#"{"id":17,"name":"Build and test","drafts":[]}"#)?;
        assert_eq!(definition.drafts, Some(Vec::new()));

        let definition: AzureDevOpsBuildDefinitionSummary =
            facet_json::from_str(r#"{"id":17,"drafts":[{"id":18,"draftOf":{"id":17}}]}"#)?;
        let drafts = definition.drafts.unwrap();
        assert_eq!(drafts[0].id.get(), 18);
        assert_eq!(drafts[0].draft_of.as_ref().unwrap().id, definition.id);
        Ok(())
    }
}
