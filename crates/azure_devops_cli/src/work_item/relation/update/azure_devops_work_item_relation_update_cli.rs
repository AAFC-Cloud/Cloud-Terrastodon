use crate::work_item::relation::AzureDevOpsWorkItemRelationWriteArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelationChangeRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::legacy_request_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;

#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemRelationUpdateArgs {
    #[facet(flatten)]
    pub args: AzureDevOpsWorkItemRelationWriteArgs,
}

impl Operation for AzureDevOpsWorkItemRelationUpdateArgs {
    type Subspace = SingleActionSubspace;
    type Output = <AzureDevOpsWorkItemRelationChangeRequest<'static> as ExecutableRequest>::Output;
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
        ActionSubspaceSpec::new(
            &[Effect::Read],
            [legacy_request_subspace_ref::<
                AzureDevOpsWorkItemRelationChangeRequest<'static>,
            >()],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let output = self.args.invoke(false, &executor).await?;
            let Some(peek) = output.peek_facet() else {
                eyre::bail!("Missing relation change result");
            };
            let json = facet_json::peek_to_string(peek)?;
            facet_json::from_str(&json).wrap_err("Decoding relation change result")
        })
    }
}

impl AzureDevOpsWorkItemRelationUpdateArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_work_item_relation_update(
    args: &mut AzureDevOpsWorkItemRelationUpdateArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.args
        .relation
        .authentication
        .pin_authentication_scope(&args.args.relation.org, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemRelationUpdateArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsWorkItemRelationUpdateArgs,
    cli {
        ask_by_default: true,
    },
);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemRelationUpdateArgs,
    prepare_work_item_relation_update
);
