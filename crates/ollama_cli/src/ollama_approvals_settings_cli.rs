use crate::OllamaApprovalsSettingsSubspace;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentChatSettings;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Show or update Agent Chat settings for future turns.
#[derive(Debug, Clone, Facet)]
pub struct OllamaApprovalsSettingsArgs {
    /// Maximum estimated tokens in each tool result shared with the model.
    #[facet(figue::named)]
    pub max_result_tokens: Option<usize>,
    /// Shared token allowance between model responses when the context size is unknown.
    #[facet(figue::named)]
    pub unknown_context_tokens: Option<usize>,
}

impl OllamaApprovalsSettingsArgs {
    fn apply(self, executor: &CloudTerrastodonExecutor) -> Result<AgentChatSettings> {
        let store = AgentApprovalStore::app_home();
        let policy = if self.max_result_tokens.is_none() && self.unknown_context_tokens.is_none() {
            store.load()?
        } else {
            executor
                .cancellation()
                .with_deferral("saving Agent Chat settings", |_| {
                    store.update_settings(|settings| {
                        if let Some(max_result_tokens) = self.max_result_tokens {
                            settings.max_result_tokens = max_result_tokens;
                        }
                        if let Some(unknown_context_tokens) = self.unknown_context_tokens {
                            settings.unknown_context_tokens = unknown_context_tokens;
                        }
                    })
                })?
        };
        Ok(policy.settings)
    }

    pub fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.apply(executor)?))
    }
}

impl Operation for OllamaApprovalsSettingsArgs {
    type Subspace = OllamaApprovalsSettingsSubspace;
    type Output = AgentChatSettings;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        if self.max_result_tokens.is_none() && self.unknown_context_tokens.is_none() {
            OllamaApprovalsSettingsSubspace::Show
        } else {
            OllamaApprovalsSettingsSubspace::Update
        }
    }

    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec {
        match subspace {
            OllamaApprovalsSettingsSubspace::Show => ActionSubspaceSpec::leaf(&[Effect::Read]),
            OllamaApprovalsSettingsSubspace::Update => {
                ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
            }
        }
    }

    fn validate(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.apply(&executor) })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaApprovalsSettingsArgs);

cloud_terrastodon_registry::register_operation!(
    OllamaApprovalsSettingsArgs,
    cli {
        ask_by_default: true,
    },
);
