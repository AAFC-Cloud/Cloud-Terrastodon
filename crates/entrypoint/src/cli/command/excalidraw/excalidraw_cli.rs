use super::excalidraw_add_folder_cli::ExcalidrawAddFolderArgs;
use super::excalidraw_copy_cli::ExcalidrawCopyArgs;
use super::excalidraw_discover_cli::ExcalidrawDiscoverArgs;
use super::excalidraw_edit_cli::ExcalidrawEditArgs;
use super::excalidraw_export_cli::ExcalidrawExportArgs;
use super::excalidraw_folders_cli::ExcalidrawFoldersArgs;
use super::excalidraw_history_cli::ExcalidrawHistoryArgs;
use super::excalidraw_icon_cli::ExcalidrawIconArgs;
use super::excalidraw_icons_cli::ExcalidrawIconsArgs;
use super::excalidraw_image_cli::ExcalidrawImageArgs;
use super::excalidraw_import_cli::ExcalidrawImportArgs;
use super::excalidraw_interactive_cli::ExcalidrawInteractiveArgs;
use super::excalidraw_list_cli::ExcalidrawListArgs;
use super::excalidraw_new_cli::ExcalidrawNewArgs;
use super::excalidraw_redo_cli::ExcalidrawRedoArgs;
use super::excalidraw_remove_folder_cli::ExcalidrawRemoveFolderArgs;
use super::excalidraw_restore_cli::ExcalidrawRestoreArgs;
use super::excalidraw_show_cli::ExcalidrawShowArgs;
use super::excalidraw_undo_cli::ExcalidrawUndoArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Work with editable Excalidraw documents on disk.
#[derive(Debug, Facet)]
pub struct ExcalidrawArgs {
    #[facet(figue::subcommand)]
    pub command: ExcalidrawCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum ExcalidrawCommand {
    /// Search linked CT icons with fuzzy matching.
    Icons(ExcalidrawIconsArgs),
    /// Insert a CT registry icon as a portable vector image.
    Icon(ExcalidrawIconArgs),
    /// Insert an original PNG or JPEG into the managed drawing.
    Image(ExcalidrawImageArgs),
    /// List recently edited managed drawings and their saved viewports.
    List(ExcalidrawListArgs),
    /// Create a blank drawing in the local canvas library.
    New(ExcalidrawNewArgs),
    /// Copy the current or a previous revision into a new drawing.
    Copy(ExcalidrawCopyArgs),
    /// Import a local Excalidraw, embedded PNG/SVG or JSON Canvas file without changing it.
    Import(ExcalidrawImportArgs),
    /// Inspect the visible elements, IDs, selection, revision and last viewport.
    Show(ExcalidrawShowArgs),
    /// List configured local discovery roots.
    Folders(ExcalidrawFoldersArgs),
    /// Add a discovery root without changing its contents.
    AddFolder(ExcalidrawAddFolderArgs),
    /// Stop discovering a folder without deleting its files.
    RemoveFolder(ExcalidrawRemoveFolderArgs),
    /// Find validated scenes under explicitly configured roots only.
    Discover(ExcalidrawDiscoverArgs),
    /// Apply one atomic batch of typed drawing actions. See docs/native-canvas.md.
    Edit(ExcalidrawEditArgs),
    /// List all revisions, including undo, redo and restore steps.
    History(ExcalidrawHistoryArgs),
    /// Undo one saved edit, including after a restart.
    Undo(ExcalidrawUndoArgs),
    /// Reapply a previously undone edit.
    Redo(ExcalidrawRedoArgs),
    /// Restore a revision as a new, undoable history entry.
    Restore(ExcalidrawRestoreArgs),
    /// Create a portable drawing in a new file. The extension selects the format.
    Export(ExcalidrawExportArgs),
    /// Watch a drawing, display canvas answers, and publish live test updates and logs.
    Interactive(ExcalidrawInteractiveArgs),
}

impl ExcalidrawArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            ExcalidrawCommand::Icons(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Icon(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Image(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::List(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::New(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Copy(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Import(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Show(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Folders(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::AddFolder(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::RemoveFolder(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Discover(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Edit(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::History(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Undo(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Redo(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Restore(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Export(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Interactive(args) => {
                Box::pin(args.invoke(executor.cancellation())).await
            }
        }
    }
}

cloud_terrastodon_registry::register_thing!(ExcalidrawArgs);
cloud_terrastodon_registry::register_thing!(ExcalidrawCommand);
