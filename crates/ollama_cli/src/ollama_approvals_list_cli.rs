use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_shell::AgentApprovalEntry;
use cloud_terrastodon_shell::AgentApprovalStore;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Show effective rules for all tool, command, and result gates.
#[derive(Debug, Clone, Facet)]
pub struct OllamaApprovalsListArgs {}

impl OllamaApprovalsListArgs {
    pub fn invoke(self) -> Result<CliOutput> {
        let policy = AgentApprovalStore::app_home().load()?;
        Ok(CliOutput::facet(policy.entries()?))
    }
}

impl Operation for OllamaApprovalsListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AgentApprovalEntry>;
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
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { AgentApprovalStore::app_home().load()?.entries() })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaApprovalsListArgs);

cloud_terrastodon_registry::register_operation!(
    OllamaApprovalsListArgs,
    cli {
        ask_by_default: true,
    },
);
