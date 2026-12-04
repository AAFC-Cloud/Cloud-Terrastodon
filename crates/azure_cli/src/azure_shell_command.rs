use crate::AzureShellIdentity;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use eyre::Result;
use eyre::WrapErr;
use facet::Shape;

/// An Azure CLI leaf admitted to standalone shell pipelines.
///
/// Shell invocations run on background workers, so the admitted leaves must
/// return Send futures even when other commands in the CLI group cannot.
pub trait AzureShellCommand: Send + Sync {
    fn argument_shape(&self) -> &'static Shape;
    /// Describe the result type without running the command.
    fn output_shape(&self) -> &'static Shape;

    /// Bind any Azure identity required for execution and return the pinned selection for review.
    fn prepare<'a>(
        &'a mut self,
        _executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<AzureShellIdentity>> {
        Box::pin(async { Ok(None) })
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput>;
}

/// Pin a bearer selection so the command executes under the same identity shown for approval.
pub(crate) async fn prepare_azure_shell_identity(
    arguments: &mut AzureAuthenticationArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<AzureShellIdentity>> {
    let authentication = arguments
        .resolve(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")?;
    *arguments = authentication.into();
    Ok(Some(AzureShellIdentity::Azure(authentication)))
}
