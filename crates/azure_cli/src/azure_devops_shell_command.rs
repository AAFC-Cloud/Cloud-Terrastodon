use crate::AzureShellCommand;
use crate::AzureShellIdentity;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure_devops_cli::AzureDevOpsArgs;
use cloud_terrastodon_azure_devops_cli::AzureDevOpsCommand;
use cloud_terrastodon_azure_devops_cli::organization::AzureDevOpsOrganizationCommand;
use cloud_terrastodon_azure_devops_cli::organization::AzureDevOpsOrganizationShowArgs;
use cloud_terrastodon_azure_devops_cli::work_item::AzureDevOpsWorkItemCommand;
use cloud_terrastodon_azure_devops_cli::work_item::show::AzureDevOpsWorkItemShowArgs;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use facet::Facet;
use facet::Shape;

pub(crate) fn azure_devops_shell_command(
    args: &mut AzureDevOpsArgs,
) -> Option<&mut dyn AzureShellCommand> {
    match &mut args.command {
        AzureDevOpsCommand::Organization(args) => match &mut args.command {
            AzureDevOpsOrganizationCommand::Show(args) => Some(args),
            _ => None,
        },
        AzureDevOpsCommand::WorkItem(args) => match &mut args.command {
            AzureDevOpsWorkItemCommand::Show(args) => Some(args),
            _ => None,
        },
        _ => None,
    }
}

impl AzureShellCommand for AzureDevOpsOrganizationShowArgs {
    fn argument_shape(&self) -> &'static Shape {
        Self::SHAPE
    }

    fn output_shape(&self) -> &'static Shape {
        AzureDevOpsOrganizationShowArgs::output_shape(self)
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(AzureDevOpsOrganizationShowArgs::invoke(self, executor))
    }
}

impl AzureShellCommand for AzureDevOpsWorkItemShowArgs {
    fn argument_shape(&self) -> &'static Shape {
        Self::SHAPE
    }

    fn output_shape(&self) -> &'static Shape {
        AzureDevOpsWorkItemShowArgs::output_shape(self)
    }

    fn prepare<'a>(
        &'a mut self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<AzureShellIdentity>> {
        Box::pin(async move {
            let selection = self.authentication.resolve(&self.org, executor).await?;
            self.authentication = selection.into();
            Ok(Some(AzureShellIdentity::AzureDevOps {
                organization: self.org.clone(),
                authentication: selection,
            }))
        })
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(self.clone().invoke(executor))
    }
}
