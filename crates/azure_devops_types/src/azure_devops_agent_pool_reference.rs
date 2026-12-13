use crate::AzureDevOpsAgentPoolId;
use crate::AzureDevOpsAgentPoolName;
use arbitrary::Arbitrary;
use facet::Facet;

/// The shallow agent pool embedded in a build queue.
///
/// See Microsoft's [TaskAgentPoolReference 7.1 schema](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/definitions/list?view=azure-devops-rest-7.1#taskagentpoolreference).
/// This build response shape does not require the ownership and configuration
/// metadata of a full [`crate::AzureDevOpsAgentPool`]. Azure DevOps omits
/// `isHosted` on embedded self-hosted pool references in `build/definitions`
/// responses (`api-version=7.1`).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsAgentPoolReference {
    pub id: AzureDevOpsAgentPoolId,
    pub name: AzureDevOpsAgentPoolName,
    pub is_hosted: Option<bool>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsAgentPoolReference);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsAgentPoolReference);

#[cfg(test)]
mod tests {
    use super::*;
    use eyre::Result;

    #[test]
    fn decodes_pool_reference_with_or_without_is_hosted() -> Result<()> {
        let hosted: AzureDevOpsAgentPoolReference =
            facet_json::from_str(r#"{"id": 9, "name": "Azure Pipelines", "isHosted": true}"#)?;
        assert_eq!(hosted.id, AzureDevOpsAgentPoolId::new(9));
        assert_eq!(&*hosted.name, "Azure Pipelines");
        assert_eq!(hosted.is_hosted, Some(true));

        let self_hosted: AzureDevOpsAgentPoolReference =
            facet_json::from_str(r#"{"id": 11, "name": "Example-VMSS-Pool"}"#)?;
        assert_eq!(self_hosted.id, AzureDevOpsAgentPoolId::new(11));
        assert_eq!(&*self_hosted.name, "Example-VMSS-Pool");
        assert_eq!(self_hosted.is_hosted, None);
        Ok(())
    }
}
