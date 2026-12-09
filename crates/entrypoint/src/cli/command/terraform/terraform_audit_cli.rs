use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_hcl::discover_terraform_source_dirs;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::path::PathBuf;

/// Identify and report Terraform provider issues.
#[derive(Facet, Debug, Clone)]
pub struct TerraformAuditArgs {
    #[facet(figue::positional, default = PathBuf::from("."))]
    pub source_dir: PathBuf,
    #[facet(figue::named, default = false)]
    pub recursive: bool,
    /// Apply audit fixes to the discovered Terraform files.
    #[facet(figue::named, default = false)]
    pub fix: bool,
}

impl Operation for TerraformAuditArgs {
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
        ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.invoke(executor.cancellation()).await })
    }
}

impl TerraformAuditArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<()> {
        if self.recursive {
            let source_dirs = discover_terraform_source_dirs(self.source_dir).await?;
            for dir in source_dirs {
                cloud_terrastodon_hcl::audit_with_fix(&dir, self.fix, cancellation).await?;
            }
        } else {
            cloud_terrastodon_hcl::audit_with_fix(&self.source_dir, self.fix, cancellation).await?;
        }

        Ok(())
    }
}

cloud_terrastodon_registry::register_thing!(TerraformAuditArgs);
cloud_terrastodon_registry::register_operation!(
    TerraformAuditArgs,
    cli {
        ask_by_default: true,
    },
);
