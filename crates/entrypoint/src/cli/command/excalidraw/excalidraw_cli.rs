use super::excalidraw_add_folder_cli::ExcalidrawAddFolderArgs;
use super::excalidraw_copy_cli::ExcalidrawCopyArgs;
use super::excalidraw_copy_elements_cli::ExcalidrawCopyElementsArgs;
use super::excalidraw_copy_style_cli::ExcalidrawCopyStyleArgs;
use super::excalidraw_discover_cli::ExcalidrawDiscoverArgs;
use super::excalidraw_edit_cli::ExcalidrawEditArgs;
use super::excalidraw_export_cli::ExcalidrawExportArgs;
use super::excalidraw_find_cli::ExcalidrawFindArgs;
use super::excalidraw_folders_cli::ExcalidrawFoldersArgs;
use super::excalidraw_history_cli::ExcalidrawHistoryArgs;
use super::excalidraw_icon_cli::ExcalidrawIconArgs;
use super::excalidraw_icons_cli::ExcalidrawIconsArgs;
use super::excalidraw_image_cli::ExcalidrawImageArgs;
use super::excalidraw_images_cli::ExcalidrawImagesArgs;
use super::excalidraw_import_cli::ExcalidrawImportArgs;
use super::excalidraw_interactive_cli::ExcalidrawInteractiveArgs;
use super::excalidraw_list_cli::ExcalidrawListArgs;
use super::excalidraw_new_cli::ExcalidrawNewArgs;
use super::excalidraw_paste_elements_cli::ExcalidrawPasteElementsArgs;
use super::excalidraw_redo_cli::ExcalidrawRedoArgs;
use super::excalidraw_remove_folder_cli::ExcalidrawRemoveFolderArgs;
use super::excalidraw_rename_cli::ExcalidrawRenameArgs;
use super::excalidraw_restore_cli::ExcalidrawRestoreArgs;
use super::excalidraw_shortcuts_cli::ExcalidrawShortcutsArgs;
use super::excalidraw_show_cli::ExcalidrawShowArgs;
use super::excalidraw_undo_cli::ExcalidrawUndoArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_excalidraw::CanvasExportRegion;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_ui_egui::canvas::CanvasAddress;
use cloud_terrastodon_ui_egui::format_shell_command;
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
    /// Search the native canvas keyboard shortcuts and gestures.
    Shortcuts(ExcalidrawShortcutsArgs),
    /// Search linked CT icons with fuzzy matching.
    Icons(ExcalidrawIconsArgs),
    /// Insert a CT registry icon as a portable vector image.
    Icon(ExcalidrawIconArgs),
    /// Insert an original PNG, JPEG, GIF, WebP, BMP or ICO into the managed drawing.
    Image(ExcalidrawImageArgs),
    /// Inspect the original images and report any that cannot be displayed.
    Images(ExcalidrawImagesArgs),
    /// List recently edited managed drawings and their saved viewports.
    List(ExcalidrawListArgs),
    /// Create a blank drawing in the local canvas library.
    New(ExcalidrawNewArgs),
    /// Change the library name and keep the drawing's history.
    Rename(ExcalidrawRenameArgs),
    /// Copy the current or a previous revision into a new drawing.
    Copy(ExcalidrawCopyArgs),
    /// Save the selected elements and their images to a new clipboard JSON file.
    CopyElements(ExcalidrawCopyElementsArgs),
    /// Read paint from a selection or element as a reusable paste_style edit.
    CopyStyle(ExcalidrawCopyStyleArgs),
    /// Paste a clipboard file or Excalidraw scene at a chosen location.
    PasteElements(ExcalidrawPasteElementsArgs),
    /// Import a local Excalidraw, embedded PNG/SVG or JSON Canvas file without changing it.
    Import(ExcalidrawImportArgs),
    /// Inspect the visible elements, IDs, selection, revision and last viewport.
    Show(ExcalidrawShowArgs),
    /// Find words in drawing text, named frames and local references.
    Find(ExcalidrawFindArgs),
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

impl From<CanvasAddress> for ExcalidrawArgs {
    fn from(address: CanvasAddress) -> Self {
        let command = match address {
            CanvasAddress::Shortcuts(query) => {
                ExcalidrawCommand::Shortcuts(ExcalidrawShortcutsArgs { query })
            }
            CanvasAddress::List => ExcalidrawCommand::List(ExcalidrawListArgs {}),
            CanvasAddress::Folders => ExcalidrawCommand::Folders(ExcalidrawFoldersArgs {}),
            CanvasAddress::Discover => ExcalidrawCommand::Discover(ExcalidrawDiscoverArgs {}),
            CanvasAddress::History(id) => ExcalidrawCommand::History(ExcalidrawHistoryArgs { id }),
            CanvasAddress::Find {
                id,
                query,
                revision,
            } => ExcalidrawCommand::Find(ExcalidrawFindArgs {
                id,
                query,
                revision,
            }),
            CanvasAddress::Show { id, revision } => {
                ExcalidrawCommand::Show(ExcalidrawShowArgs { id, revision })
            }
            CanvasAddress::Export {
                id,
                revision,
                path,
                options,
            } => ExcalidrawCommand::Export(ExcalidrawExportArgs {
                id,
                path,
                revision: Some(revision),
                allow_lossy: options.allow_lossy,
                embed_scene: options.embed_scene,
                current_view: options.region == CanvasExportRegion::View,
                selection: options.region == CanvasExportRegion::Selection,
                scale: options.scale,
            }),
        };
        Self { command }
    }
}

pub(in crate::cli::command) fn format_canvas_command(address: CanvasAddress) -> Result<String> {
    format_shell_command("ct excalidraw".into(), &ExcalidrawArgs::from(address))
}

impl ExcalidrawArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            ExcalidrawCommand::Shortcuts(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Icons(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Icon(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Image(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Images(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::List(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::New(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Rename(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Copy(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::CopyElements(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::CopyStyle(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::PasteElements(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Import(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Show(args) => Box::pin(args.invoke(executor)).await,
            ExcalidrawCommand::Find(args) => Box::pin(args.invoke(executor)).await,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;
    use crate::cli::CloudTerrastodonCommand;
    use cloud_terrastodon_app::App;
    use cloud_terrastodon_excalidraw::CanvasExportOptions;
    use cloud_terrastodon_excalidraw::CanvasId;
    use figue::ToArgs;

    #[test]
    fn icon_arguments_validate_early_and_round_trip_through_the_registered_cli() -> Result<()> {
        let app = App::new("cloud_terrastodon", "test");
        let id = CanvasId::new();
        let icon = "AzureStorageAccountIcon";
        let command = ExcalidrawArgs {
            command: ExcalidrawCommand::Icon(ExcalidrawIconArgs {
                id,
                key: icon.parse()?,
                x: Some((-43.5).try_into()?),
                y: Some(0.0.try_into()?),
                width: Some(0.5.try_into()?),
            }),
        };
        let args = command.to_args()?;
        let parsed = app
            .parse_registered_from::<Cli>(std::iter::once("excalidraw".into()).chain(args))?
            .into_result()
            .map_err(|error| eyre::eyre!("Failed to parse icon arguments: {error:?}"))?
            .get();
        let Some(CloudTerrastodonCommand::Excalidraw(ExcalidrawArgs {
            command: ExcalidrawCommand::Icon(parsed),
        })) = parsed.host.command
        else {
            panic!("Expected an icon command")
        };
        assert_eq!(parsed.id, id);
        assert_eq!(parsed.key.to_string(), icon);
        assert_eq!(parsed.x.unwrap().get(), -43.5);
        assert_eq!(parsed.y.unwrap().get(), 0.);
        assert_eq!(parsed.width.unwrap().get(), 0.5);
        let id = id.to_string();
        for [key, argument, value] in [
            ["MissingSyntheticIcon", "--x", "32"],
            [icon, "--width", "0"],
            [icon, "--x", "NaN"],
            [icon, "--y", "inf"],
        ] {
            let args = ["excalidraw", "icon", &id, key, argument, value];
            assert!(
                app.parse_registered_from::<Cli>(args)?
                    .into_result()
                    .is_err(),
                "{args:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn canvas_addresses_use_the_registered_cli_and_keep_export_choices() -> Result<()> {
        let app = App::new("cloud_terrastodon", "test");
        let id = CanvasId::new();
        let filtered =
            format_canvas_command(CanvasAddress::Shortcuts(Some("distribute vertical".into())))?;
        assert!(filtered.starts_with("ct excalidraw shortcuts "));
        #[cfg(windows)]
        assert!(filtered.contains("'distribute vertical'"), "{filtered}");
        let phrase = "Review team's draft";
        let find = format_canvas_command(CanvasAddress::Find {
            id,
            query: phrase.into(),
            revision: Some(7),
        })?;
        assert!(
            find.starts_with("ct excalidraw find ")
                && find.contains(&id.to_string())
                && (find.contains("--revision 7") || find.contains("--revision=7")),
            "{find}"
        );
        #[cfg(windows)]
        assert!(find.contains("'Review team''s draft'"), "{find}");
        // The user may be looking for a literal option name in a diagram.
        let literal = format_canvas_command(CanvasAddress::Find {
            id,
            query: "--revision".into(),
            revision: Some(7),
        })?;
        assert!(literal.ends_with(" -- --revision"), "{literal}");
        let selected = format_canvas_command(CanvasAddress::Show {
            id,
            revision: Some(2),
        })?;
        let parsed = app
            .parse_registered_from::<Cli>(selected.split_whitespace().skip(1))?
            .into_result()
            .map_err(|error| eyre::eyre!("Failed to parse {selected}: {error:?}"))?
            .get();
        let Some(CloudTerrastodonCommand::Excalidraw(ExcalidrawArgs {
            command: ExcalidrawCommand::Show(show),
        })) = parsed.host.command
        else {
            panic!("Unexpected command for {selected}")
        };
        assert_eq!((show.id, show.revision), (id, Some(2)));
        let path = "design notes/Lena's ‘review’ $draft.png";
        let address = CanvasAddress::Export {
            id,
            revision: 7,
            path: path.into(),
            options: CanvasExportOptions {
                scale: Some(1.75),
                embed_scene: true,
                region: CanvasExportRegion::View,
                allow_lossy: false,
            },
        };
        let display = format_canvas_command(address.clone())?;
        #[cfg(windows)]
        assert!(
            display.contains("'design notes/Lena''s ‘‘review’’ $draft.png'"),
            "{display}"
        );
        let args = ExcalidrawArgs::from(address).to_args()?;
        let parsed = app
            .parse_registered_from::<Cli>(std::iter::once("excalidraw".into()).chain(args))?
            .into_result()
            .map_err(|error| eyre::eyre!("Failed to parse {display}: {error:?}"))?
            .get();
        let Some(CloudTerrastodonCommand::Excalidraw(ExcalidrawArgs {
            command: ExcalidrawCommand::Export(export),
        })) = parsed.host.command
        else {
            panic!("Unexpected command for {display}")
        };
        assert_eq!(export.id, id);
        assert_eq!(export.path, std::path::Path::new(path));
        assert_eq!(export.revision, Some(7));
        assert_eq!(export.scale, Some(1.75));
        assert!(
            export.current_view && !export.selection && export.embed_scene && !export.allow_lossy
        );
        let selected = CanvasAddress::Export {
            id,
            revision: 7,
            path: "selected layers.svg".into(),
            options: CanvasExportOptions {
                region: CanvasExportRegion::Selection,
                ..Default::default()
            },
        };
        let display = format_canvas_command(selected)?;
        assert!(display.contains("--selection"), "{display}");
        assert!(!display.contains("--current-view"), "{display}");
        Ok(())
    }
}
