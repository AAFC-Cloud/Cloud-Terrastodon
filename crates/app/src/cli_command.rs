use crate::CliCommandArguments;
use crate::CliFamilyFuture;
use crate::CliOutput;
use crate::CliPipelineInput;
use crate::RegisteredCliPrepare;
use crate::RegisteredCliTextFormatter;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_registry::SharedFacetValue;
use facet::Facet;
use facet::Shape;

/// A CLI leaf whose typed invocation can also run in the shell.
pub trait CliCommand: CliCommandArguments + SharedFacetValue {
    fn output_shape(&self) -> &'static Shape;

    fn streams_rows(&self) -> bool {
        false
    }

    /// Whether invoking this leaf goes through the executor's operation admission.
    fn admits_operation_at_dispatch(&self) -> bool {
        false
    }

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

    /// Snapshot the typed command arguments for structured inspection in UIs.
    fn args_output(&self) -> Option<CliOutput> {
        None
    }

    /// Bind any identity the command will use so the shell can show it for approval.
    fn prepare<'a>(
        &'a mut self,
        _executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<ResolvedAuthenticationScope>> {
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

impl<T> CliCommand for T
where
    T: Operation<Error = eyre::Report> + Facet<'static> + Clone + Send + Sync + 'static,
    T::Output: Facet<'static> + Send + Sync + 'static,
{
    fn output_shape(&self) -> &'static Shape {
        T::Output::SHAPE
    }

    fn streams_rows(&self) -> bool {
        T::STREAMS_ROWS
    }

    fn admits_operation_at_dispatch(&self) -> bool {
        true
    }

    fn invocation_plan(&self) -> Option<InvocationPlan> {
        ExecutableRequest::invocation_plan(self)
    }

    fn args_output(&self) -> Option<CliOutput> {
        Some(CliOutput::facet(self.clone()))
    }

    fn prepare<'a>(
        &'a mut self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<ResolvedAuthenticationScope>> {
        Box::pin(async move {
            self.validate()?;
            RegisteredCliPrepare::prepare(self, executor).await
        })
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        let owned = self.clone();
        Box::pin(async move {
            let output = owned.execute(executor).invoke_approved_root().await?;
            RegisteredCliTextFormatter::format_output(T::OPERATION_SHAPE, output)
        })
    }
}
