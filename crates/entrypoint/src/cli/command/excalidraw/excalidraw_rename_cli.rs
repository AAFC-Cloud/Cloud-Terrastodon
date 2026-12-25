use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use cloud_terrastodon_excalidraw::CanvasTitle;
use eyre::Result;
use facet::Facet;

/// Rename a managed drawing without changing the source file or undo history.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawRenameArgs {
    /// Drawing to rename.
    #[facet(figue::positional)]
    pub id: CanvasId,
    /// New name in the canvas library.
    #[facet(figue::positional)]
    pub title: CanvasTitle,
}

impl ExcalidrawRenameArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<CanvasSummary> {
        let base = store.summary(self.id)?;
        scope.with_deferral("Renaming a drawing", |_| store.rename(&base, self.title))
    }
}

register_canvas_operation!(ExcalidrawRenameArgs, CanvasSummary, [Read, Write]);

#[test]
fn registered_rename_validates_the_title_and_keeps_the_drawing_address() -> Result<()> {
    use super::ExcalidrawArgs;
    use super::ExcalidrawCommand;
    use crate::cli::Cli;
    use crate::cli::CloudTerrastodonCommand;
    use cloud_terrastodon_app::App;
    use cloud_terrastodon_command::CancellationToken;
    use cloud_terrastodon_excalidraw::CanvasScene;
    use figue::ToArgs;

    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let initial = store.create("First".parse()?, None, CanvasScene::blank()?)?;
    let id = initial.summary.id;
    let app = App::new("cloud_terrastodon", "test");
    let invalid = ["excalidraw", "rename", &id.to_string(), "  "];
    assert!(
        app.parse_registered_from::<Cli>(invalid)?
            .into_result()
            .is_err()
    );
    let args = ExcalidrawArgs {
        command: ExcalidrawCommand::Rename(ExcalidrawRenameArgs {
            id,
            title: "  Diagram 2 ✓  ".parse()?,
        }),
    }
    .to_args()?;
    let cli = app
        .parse_registered_from::<Cli>(std::iter::once("excalidraw".into()).chain(args))?
        .into_result()
        .map_err(|error| eyre::eyre!("Parsing a rename failed: {error:?}"))?
        .get();
    let Some(CloudTerrastodonCommand::Excalidraw(ExcalidrawArgs {
        command: ExcalidrawCommand::Rename(parsed),
    })) = cli.host.command
    else {
        panic!("Expected a rename command")
    };
    let summary = CancellationToken::new().with_scope(|scope| parsed.perform(&store, &scope))?;
    assert_eq!(summary, store.summary(id)?);
    assert_eq!(summary.revision, initial.summary.revision);
    assert_eq!(summary.title.as_str(), "Diagram 2 ✓");
    Ok(())
}
