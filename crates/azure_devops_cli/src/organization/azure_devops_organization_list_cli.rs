use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganization;
use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganizationStore;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationDescription;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_registry::Effect;
use facet::Facet;

/// List Azure DevOps organizations tracked on this device.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsOrganizationListArgs {}

impl Operation for &AzureDevOpsOrganizationListArgs {
    type Arguments<'a> = AzureDevOpsOrganizationListArgs;
    type DescribableArguments<'a> = &'a AzureDevOpsOrganizationListArgs;
    type Error = eyre::Report;
    type Output = Vec<TrackedAzureDevOpsOrganization>;

    fn arguments(&self) -> &Self::Arguments<'_> {
        self
    }

    fn describable_arguments<'a>(
        arguments: &'a Self::Arguments<'a>,
    ) -> Self::DescribableArguments<'a> {
        arguments
    }

    fn describe(_arguments: Option<Self::DescribableArguments<'_>>) -> InvocationDescription {
        InvocationDescription::for_operation::<Self::Arguments<'_>>(&[Effect::Read], [])
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            TrackedAzureDevOpsOrganizationStore::configured()
                .list_visible(executor.account_scope())
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsOrganizationListArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsOrganizationListArgs,
    cli {
        ask_by_default: true,
        read_only_usage: None,
    },
);
