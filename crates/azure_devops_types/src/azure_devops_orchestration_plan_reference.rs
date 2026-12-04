use arbitrary::Arbitrary;
use facet::Facet;
use uuid::Uuid;

/// The orchestration plan linked to a build run.
/// [Azure DevOps Builds List 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/builds/list?view=azure-devops-rest-7.1#taskorchestrationplanreference)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsOrchestrationPlanReference {
    pub plan_id: Uuid,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsOrchestrationPlanReference);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsOrchestrationPlanReference);
