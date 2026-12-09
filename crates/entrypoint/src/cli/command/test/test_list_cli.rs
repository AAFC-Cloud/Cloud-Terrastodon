use super::runtime_test_entry::RuntimeTestEntry;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_registry_execution::runtime_tests_matching;
use facet::Facet;
use facet::Shape;

/// Metadata inspection does not construct requests or resolve credentials.
#[derive(Debug, Clone, Facet)]
pub struct TestListArgs {
    /// Full-name glob; '*' matches any sequence and '?' one character.
    #[facet(figue::positional, default = "*")]
    pub pattern: String,
}

impl TestListArgs {
    pub fn invoke(self) -> eyre::Result<CliOutput> {
        Ok(CliOutput::facet(self.list()?))
    }

    fn list(&self) -> eyre::Result<Vec<RuntimeTestEntry>> {
        Ok(runtime_tests_matching(&self.pattern)?
            .into_iter()
            .map(RuntimeTestEntry::from)
            .collect())
    }
}

impl Operation for TestListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<RuntimeTestEntry>;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[])
    }

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.list() })
    }
}

cloud_terrastodon_registry::register_thing!(TestListArgs);
cloud_terrastodon_registry::register_operation!(
    TestListArgs,
    cli {
        ask_by_default: true,
    },
);
