use super::canvas_shortcut::CanvasShortcut;
use cloud_terrastodon_excalidraw::CanvasFormat;
use eframe::egui::Button;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Modifiers;

/// A request to open a file control. Choosing a destination never reads a
/// local path or writes an export until the owner confirms it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CanvasFileCommand {
    Open,
    Export(CanvasFormat),
}

impl CanvasFileCommand {
    pub fn label(self) -> String {
        match self {
            Self::Open => "Open drawing".into(),
            Self::Export(CanvasFormat::Excalidraw) => "Save Excalidraw copy".into(),
            Self::Export(format) => format!("Export {}", format.label()),
        }
    }

    fn shortcut(self) -> Option<KeyboardShortcut> {
        let command = Modifiers::COMMAND;
        match self {
            Self::Open => Some(KeyboardShortcut::new(command, Key::O)),
            Self::Export(CanvasFormat::Excalidraw) => Some(KeyboardShortcut::new(command, Key::S)),
            Self::Export(CanvasFormat::Png) => {
                Some(KeyboardShortcut::new(command | Modifiers::SHIFT, Key::E))
            }
            Self::Export(CanvasFormat::Svg | CanvasFormat::JsonCanvas) => None,
        }
    }

    pub fn shortcuts() -> impl Iterator<Item = (Self, KeyboardShortcut)> {
        std::iter::once(Self::Open)
            .chain(CanvasFormat::ALL.map(Self::Export))
            .filter_map(|command| Some((command, command.shortcut()?)))
    }

    pub fn pressed(key: Key, modifiers: Modifiers) -> Option<Self> {
        let mods = Modifiers {
            command: modifiers.command || modifiers.ctrl,
            ..modifiers
        };
        Self::shortcuts()
            .find(|(_, shortcut)| {
                shortcut.logical_key == key && mods.matches_exact(shortcut.modifiers)
            })
            .map(|(command, _)| command)
    }

    pub fn shortcut_text(self) -> Option<String> {
        self.shortcut().map(CanvasShortcut::binding)
    }

    pub fn button(self) -> Button<'static> {
        let button = Button::new(format!("{}…", self.label()));
        if let Some(shortcut) = self.shortcut_text() {
            button.shortcut_text(shortcut)
        } else {
            button
        }
    }
}
