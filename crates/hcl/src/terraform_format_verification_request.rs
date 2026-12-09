use crate::AsFormattedHclString;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;

/// Operator verification of the configured Terraform formatter using supplied HCL.
///
/// This resolves local tool configuration and executes `terraform fmt -`; it
/// therefore belongs to explicit runtime verification, not an ambient Cargo test.
#[derive(Debug, Facet)]
pub struct TerraformFormatVerificationRequest {
    pub input: String,
}

impl Operation for TerraformFormatVerificationRequest {
    type Subspace = SingleActionSubspace;
    type Output = ();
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

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, ()>
    where
        Self: 'a,
    {
        Box::pin(async move {
            self.input
                .as_formatted_hcl_string(executor.cancellation())
                .await?;
            Ok(())
        })
    }
}

cloud_terrastodon_registry::register_thing!(TerraformFormatVerificationRequest);
cloud_terrastodon_registry::register_operation!(TerraformFormatVerificationRequest, internal);
cloud_terrastodon_registry_execution::register_runtime_test!(TerraformFormatVerificationRequest => (), name = "terraform-format", effects = [Read], uncached);
