use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_pathing::AppDir;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::path::Path;
use std::path::PathBuf;

/// Copy run artifacts to a destination directory.
#[derive(Facet, Debug, Clone)]
pub struct CopyResultsArgs {
    /// Destination directory for copying results.
    #[facet(figue::positional)]
    pub dest: PathBuf,
}

impl CopyResultsArgs {
    pub async fn invoke(self, _cancellation: &CancellationScope) -> Result<()> {
        // from https://stackoverflow.com/a/78769977/11141271
        #[async_recursion::async_recursion]
        async fn copy_dir_all<S, D>(src: S, dst: D) -> Result<(), std::io::Error>
        where
            S: AsRef<Path> + Send + Sync,
            D: AsRef<Path> + Send + Sync,
        {
            tokio::fs::create_dir_all(&dst).await?;
            let mut entries = tokio::fs::read_dir(src).await?;
            while let Some(entry) = entries.next_entry().await? {
                let ty = entry.file_type().await?;
                if ty.is_dir() {
                    copy_dir_all(entry.path(), dst.as_ref().join(entry.file_name())).await?;
                } else {
                    tokio::fs::copy(entry.path(), dst.as_ref().join(entry.file_name())).await?;
                }
            }
            Ok(())
        }

        copy_dir_all(AppDir::Processed.as_path_buf(), self.dest).await?;
        Ok(())
    }
}

impl Operation for CopyResultsArgs {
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
        Box::pin(async move { Self::invoke(self, executor.cancellation()).await })
    }
}

cloud_terrastodon_registry::register_thing!(CopyResultsArgs);
cloud_terrastodon_registry::register_operation!(
    CopyResultsArgs,
    cli {
        ask_by_default: true,
    },
);
