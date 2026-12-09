use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemCopyJournal;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemCopyPlan;
use facet::Facet;

/// Typed result of a work item copy dry-run plan or executed copy journal.
#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum AzureDevOpsWorkItemCopyOutput {
    Plan(AzureDevOpsWorkItemCopyPlan),
    Journal(AzureDevOpsWorkItemCopyJournal),
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemCopyOutput);
