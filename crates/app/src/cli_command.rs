use crate::CliCommandArguments;
use crate::CliFamilyFuture;
use crate::CliOutput;
use crate::CliPipelineInput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_registry::InvocationConstraints;
use cloud_terrastodon_registry::SharedFacetValue;
use facet::Facet;
use facet::Shape;

/// A CLI leaf whose typed invocation can also run in the shell.
pub trait CliCommand: CliCommandArguments + SharedFacetValue {
    fn output_shape(&self) -> &'static Shape;

    fn pipeline_input(&self) -> CliPipelineInput {
        CliPipelineInput::Ignored
    }

    /// Bind the actual typed value into the leaf before preparing it for review.
    fn bind_pipeline_input(&mut self, _input: &CliOutput) -> eyre::Result<()> {
        eyre::bail!("this command has no pipeline argument binding");
    }

    /// Describe the required effects and declared request tree for these arguments.
    fn invocation_plan(&self) -> Option<InvocationPlan> {
        None
    }

    /// Bind any identity the command will use so the shell can show it for approval.
    fn prepare<'a>(
        &'a mut self,
        _executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<InvocationConstraints>> {
        Box::pin(async { Ok(None) })
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput>;

    /// Invoke from the terminal, where commands can use stdin or show live progress.
    fn invoke_terminal<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> CliFamilyFuture<'a> {
        self.invoke(executor)
    }

    /// Invoke the command with an optional value from a preceding pipeline stage.
    fn invoke_with_input<'a>(
        &'a self,
        _input: Option<CliOutput>,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        self.invoke(executor)
    }
}

impl<T, O> CliCommand for T
where
    T: Facet<'static> + Send + Sync + 'static,
    O: Facet<'static> + Send + Sync + 'static,
    for<'a, 'args> &'a T: Operation<Arguments<'args> = T, Output = O, Error = eyre::Report>,
{
    fn output_shape(&self) -> &'static Shape {
        O::SHAPE
    }

    fn invocation_plan(&self) -> Option<InvocationPlan> {
        ExecutableRequest::invocation_plan(&self)
    }

    fn prepare<'a>(
        &'a mut self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<InvocationConstraints>> {
        Box::pin(async move {
            <&T as Operation>::validate(self)?;
            <&T as Operation>::bind(self, executor).await
        })
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        let invocation = self.execute(executor).invoke_approved_root();
        Box::pin(async move { invocation.await.map(CliOutput::facet) })
    }
}
