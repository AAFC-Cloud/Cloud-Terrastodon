use crate::FavoritesFolderAddArgs;
use crate::FavoritesFolderMoveArgs;
use crate::FavoritesFolderRemoveArgs;
use crate::FavoritesFolderRenameArgs;
use crate::FavoritesLibrary;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Create and organize favorites folders.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesFolderArgs {
    #[facet(figue::subcommand)]
    pub command: FavoritesFolderCommand,
}

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum FavoritesFolderCommand {
    /// Create a folder.
    Add(FavoritesFolderAddArgs),
    /// Rename a folder.
    Rename(FavoritesFolderRenameArgs),
    /// Move a folder and its descendants.
    Move(FavoritesFolderMoveArgs),
    /// Preview removal of a populated folder or remove an empty folder.
    Remove(FavoritesFolderRemoveArgs),
}

impl FavoritesFolderArgs {
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        match self.command {
            FavoritesFolderCommand::Add(args) => args.invoke(executor, store, library),
            FavoritesFolderCommand::Rename(args) => args.invoke(executor, store, library),
            FavoritesFolderCommand::Move(args) => args.invoke(executor, store, library),
            FavoritesFolderCommand::Remove(args) => args.invoke(executor, store, library),
        }
    }
}
