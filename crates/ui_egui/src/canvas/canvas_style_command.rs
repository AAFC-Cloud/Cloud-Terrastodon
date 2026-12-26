use super::canvas_editor::CanvasEditor;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasStyle;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Modifiers;
use eframe::egui::Ui;
use std::time::Duration;
use std::time::Instant;

/// Like Excalidraw's actionStyles, the snapshot belongs to the editor
/// session. It works between drawings and never replaces the OS clipboard.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CanvasStyleCommand {
    Copy,
    Paste,
}

impl CanvasStyleCommand {
    pub const ALL: [Self; 2] = [Self::Copy, Self::Paste];

    pub fn name(self) -> &'static str {
        match self {
            Self::Copy => "Copy style",
            Self::Paste => "Paste style",
        }
    }

    pub fn shortcut(self) -> KeyboardShortcut {
        let key = match self {
            Self::Copy => Key::C,
            Self::Paste => Key::V,
        };
        KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT, key)
    }

    fn clipboard() -> Id {
        Id::new("ct-canvas-copied-style")
    }

    pub fn available(self, ui: &Ui) -> bool {
        self == Self::Copy
            || ui
                .ctx()
                .data(|data| data.get_temp::<CanvasStyle>(Self::clipboard()).is_some())
    }

    pub fn perform(self, editor: &mut CanvasEditor, ui: &Ui) {
        // Empty source or destination is a no-op, as in actionStyles.
        if editor.doc.selection.is_empty() || !editor.ready_for_transfer() {
            return;
        }
        if editor.busy {
            editor.error = Some("Wait for the current operation before transferring paint.".into());
            return;
        }
        editor.copied_style_until = None;
        match self {
            Self::Copy => match editor.doc.copied_style() {
                Ok(style) => {
                    ui.ctx()
                        .data_mut(|data| data.insert_temp(Self::clipboard(), style));
                    let lifetime = Duration::from_secs(2);
                    editor.copied_style_until = Some(Instant::now() + lifetime);
                    ui.ctx().request_repaint_after(lifetime);
                }
                Err(error) => editor.error = Some(format!("{error:#}")),
            },
            Self::Paste => {
                let style = ui
                    .ctx()
                    .data(|data| data.get_temp::<CanvasStyle>(Self::clipboard()));
                if let Some(style) = style {
                    editor.act(CanvasAction::PasteStyle {
                        style: Box::new(style),
                    });
                }
            }
        }
    }
}
