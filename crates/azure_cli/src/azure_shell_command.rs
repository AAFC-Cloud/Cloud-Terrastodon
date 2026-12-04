use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use facet::Shape;

/// An Azure CLI leaf admitted to standalone shell pipelines.
///
/// Shell invocations run on background workers, so the admitted leaves must
/// return Send futures even when other commands in the CLI group cannot.
pub trait AzureShellCommand: Send + Sync {
    fn argument_shape(&self) -> &'static Shape;
    /// Describe the result type without running the command.
    fn output_shape(&self) -> &'static Shape;

    /// Bind any Azure identity required for execution and return it for review.
    fn prepare<'a>(
        &'a mut self,
        _executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<AzureBearerAuthenticationSelection>> {
        Box::pin(async { Ok(None) })
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput>;
}
