use crate::FavoritesAddArgs;
use crate::FavoritesCopyArgs;
use crate::FavoritesDuplicatesArgs;
use crate::FavoritesEditArgs;
use crate::FavoritesExportArgs;
use crate::FavoritesFolderArgs;
use crate::FavoritesImportArgs;
use crate::FavoritesListArgs;
use crate::FavoritesMoveArgs;
use crate::FavoritesRemoveArgs;
use crate::FavoritesResolveArgs;
use crate::FavoritesShowArgs;
use crate::FavoritesSortArgs;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Manage private saved omnibar locations. Bulk previews require --revision and --confirm to apply.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesArgs {
    #[facet(figue::subcommand)]
    pub command: FavoritesCommand,
}

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum FavoritesCommand {
    /// List saved locations and folders. Omit --folder to search both roots.
    List(FavoritesListArgs),
    /// Inspect a saved location or folder.
    Show(FavoritesShowArgs),
    /// Save a validated native location.
    Add(FavoritesAddArgs),
    /// Change the label, folder or address of a saved location.
    Edit(FavoritesEditArgs),
    /// Move a saved item, optionally placing it before a sibling.
    Move(FavoritesMoveArgs),
    /// Copy an item or complete subtree with fresh IDs.
    Copy(FavoritesCopyArgs),
    /// Remove a favorite without affecting the destination.
    Remove(FavoritesRemoveArgs),
    /// Preview or apply a stable sort by name.
    Sort(FavoritesSortArgs),
    /// Review copies with the same format, account and destination.
    Duplicates(FavoritesDuplicatesArgs),
    /// Preview or merge a native export with fresh IDs.
    Import(FavoritesImportArgs),
    /// Preview or export both roots or a single folder. Files may contain sensitive names and account IDs.
    Export(FavoritesExportArgs),
    /// Read a favorited work item or selected groups as a typed value.
    Resolve(FavoritesResolveArgs),
    /// Organize folders.
    Folder(FavoritesFolderArgs),
}

impl FavoritesArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        // A user-launched notebook can also have User origin. The library
        // is private to the standalone human caller.
        ensure!(
            matches!(executor.caller(), CallerPrincipal::Human),
            "Favorites are available only to the standalone user"
        );
        let store = FavoritesStore::for_demo_scope(
            executor.account_scope().map(|scope| scope.account_id()),
        );
        self.invoke_in(executor, store).await
    }

    async fn invoke_in(
        self,
        executor: &CloudTerrastodonExecutor,
        store: FavoritesStore,
    ) -> Result<CliOutput> {
        let library = store.load()?;
        match self.command {
            FavoritesCommand::List(args) => args.invoke(executor, &store, &library),
            FavoritesCommand::Show(args) => args.invoke(executor, &store, &library),
            FavoritesCommand::Add(args) => Box::pin(args.invoke(executor, &store, &library)).await,
            FavoritesCommand::Edit(args) => Box::pin(args.invoke(executor, &store, &library)).await,
            FavoritesCommand::Move(args) => args.invoke(executor, &store, &library),
            FavoritesCommand::Copy(args) => args.invoke(executor, &store, &library),
            FavoritesCommand::Remove(args) => args.invoke(executor, &store, &library),
            FavoritesCommand::Sort(args) => args.invoke(executor, &store, &library),
            FavoritesCommand::Duplicates(args) => args.invoke(executor, &store, &library),
            FavoritesCommand::Import(args) => args.invoke(executor, &store, &library),
            FavoritesCommand::Export(args) => args.invoke(executor, &store, &library),
            FavoritesCommand::Resolve(args) => {
                Box::pin(args.invoke(executor, &store, &library)).await
            }
            FavoritesCommand::Folder(args) => args.invoke(executor, &store, &library),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn favorites_user_gate_precedes_private_library_access() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                for caller in [
                    CallerPrincipal::AnonymousAgent,
                    CallerPrincipal::NotebookCell {
                        notebook_id: "book".into(),
                        cell_id: "cell".into(),
                        origin: ExecutionOrigin::User,
                        chat_id: None,
                    },
                ] {
                    let args = FavoritesArgs {
                        command: FavoritesCommand::List(FavoritesListArgs {
                            folder: None,
                            search: Default::default(),
                        }),
                    };
                    let result = args.invoke(&executor.clone().with_caller(caller)).await;
                    assert!(
                        result.is_err_and(|error| error.to_string().contains("standalone user"))
                    );
                }
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn favorites_cli_publishes_reviewed_changes_and_rejects_stale_commands() -> Result<()> {
        use crate::FavoriteRow;
        use crate::FavoritesReport;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let root = tempfile::tempdir()?;
                let store = FavoritesStore::new(root.path().join("favorites"));
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let run = async |words: &[&str]| {
                    let args = figue::from_slice::<FavoritesArgs>(words)
                        .into_result()
                        .map_err(|e| eyre::eyre!("{e:?}"))?
                        .get();
                    args.invoke_in(&executor, store.clone()).await
                };
                let result = run(&[
                    "add",
                    "--name",
                    "Reading",
                    "--folder",
                    "bar",
                    "--address",
                    "ct notebook list",
                ])
                .await?;
                let result = result.peek_facet().unwrap().get::<FavoritesReport>()?;
                assert_eq!(result.revision, 1);
                let id = result.items[0].id.to_string();
                let portable = run(&[
                    "add",
                    "--name",
                    "Item",
                    "--folder",
                    "other",
                    "--address",
                    "https://dev.azure.com/example/Platform/_workitems/edit/4",
                ])
                .await?;
                assert_eq!(
                    portable
                        .peek_facet()
                        .unwrap()
                        .get::<FavoritesReport>()?
                        .revision,
                    2
                );
                let preview = run(&["copy", &id, "--folder", "other"]).await?;
                assert!(
                    preview
                        .peek_facet()
                        .unwrap()
                        .get::<FavoritesReport>()?
                        .preview
                );
                assert_eq!(store.load()?.revision(), 2);
                run(&[
                    "copy",
                    &id,
                    "--folder",
                    "other",
                    "--revision",
                    "2",
                    "--confirm",
                ])
                .await?;
                assert_eq!(store.load()?.duplicates().len(), 1);
                assert!(run(&["remove", &id, "--revision", "2"]).await.is_err());
                let items = run(&["list", "--folder", "other"]).await?;
                let items = items.peek_facet().unwrap().get::<Vec<FavoriteRow>>()?;
                assert_eq!(items.len(), 2);
                assert_eq!(items[1].address.as_deref(), Some("ct notebook list"));
                assert!(run(&["resolve", &id]).await.is_err());
                assert!(
                    run(&[
                        "add",
                        "--name",
                        "Bad",
                        "--folder",
                        "bar",
                        "--address",
                        "ct notebook list | var set x"
                    ])
                    .await
                    .is_err()
                );
                assert_eq!(store.load()?.revision(), 3);
                eyre::Ok(())
            })
            .await
    }
}
