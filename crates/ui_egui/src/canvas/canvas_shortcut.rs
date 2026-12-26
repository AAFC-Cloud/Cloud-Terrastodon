use super::canvas_file_command::CanvasFileCommand;
use super::canvas_keyboard::COPY_IMAGE_KEY;
use super::canvas_keyboard::GROUP_KEY;
use super::canvas_keyboard::ICON_KEY;
use super::canvas_keyboard::UNGROUP_KEY;
use super::canvas_keyboard::ZEN_KEY;
use super::canvas_keyboard::align_shortcuts;
use super::canvas_keyboard::distribution_shortcuts;
use super::canvas_keyboard::flip_shortcuts;
use super::canvas_keyboard::layer_shortcuts;
use super::canvas_shortcut_section::CanvasShortcutSection;
use super::canvas_style_command::CanvasStyleCommand;
use super::canvas_tool::CanvasTool;
use eframe::egui::Align;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Layout;
use eframe::egui::ModifierNames;
use eframe::egui::Modifiers;
use eframe::egui::Response;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use facet::Facet;

/// A searchable entry in the editor and CLI shortcut reference. Include
/// gestures with modifiers because a key alone can mean something else.
#[derive(Clone, Debug, PartialEq, Eq, Facet)]
pub struct CanvasShortcut {
    pub section: CanvasShortcutSection,
    pub action: String,
    pub keys: String,
}

impl CanvasShortcut {
    /// Use platform names, including on a headless CLI. Keep punctuation
    /// as printed on the key instead of labels like "OpenBracket".
    pub(super) fn binding(shortcut: KeyboardShortcut) -> String {
        let names = ModifierNames {
            is_short: matches!(
                shortcut.logical_key,
                Key::OpenBracket | Key::CloseBracket | Key::Plus | Key::Minus
            ),
            ..ModifierNames::NAMES
        };
        shortcut.format(&names, cfg!(target_os = "macos"))
    }

    pub(super) fn command_key(key: Key) -> String {
        Self::binding(KeyboardShortcut::new(Modifiers::COMMAND, key))
    }

    pub(super) fn command_name() -> String {
        ModifierNames::NAMES.format(&Modifiers::COMMAND, cfg!(target_os = "macos"))
    }

    pub(super) fn alt_name() -> String {
        ModifierNames::NAMES.format(&Modifiers::ALT, cfg!(target_os = "macos"))
    }

    pub(super) fn redo_keys() -> String {
        let key = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        format!("{} / {}", Self::binding(key), Self::command_key(Key::Y))
    }

    pub fn search(query: &str) -> Vec<Self> {
        let normalize = |s: &str| s.to_ascii_lowercase().replace('−', "-");
        let query = normalize(query);
        let mut rows = Vec::new();
        let mut add = |section: CanvasShortcutSection, action: &str, keys: &str| {
            if !query.is_empty() {
                let all = normalize(&format!("{} {action} {keys}", section.title()));
                if !query.split_whitespace().all(|word| all.contains(word)) {
                    return;
                }
            }
            rows.push(Self {
                section,
                action: action.to_owned(),
                keys: keys.to_owned(),
            });
        };
        let cmd = Self::command_name();
        let alt = Self::alt_name();
        for (tool, keys) in CanvasTool::ITEMS {
            add(
                CanvasShortcutSection::Tools,
                tool.label(),
                &CanvasTool::key_names(keys),
            );
        }
        add(
            CanvasShortcutSection::Tools,
            "Insert CT icon",
            &Self::binding(ICON_KEY),
        );
        add(
            CanvasShortcutSection::Tools,
            "Keep drawing with this tool",
            "Q",
        );
        add(
            CanvasShortcutSection::Drawing,
            "Toggle curved arrow",
            "A with Arrow active",
        );
        add(
            CanvasShortcutSection::Drawing,
            "Finish a path",
            "Enter or double-click",
        );
        add(
            CanvasShortcutSection::Drawing,
            "Remove last point",
            "Backspace",
        );
        add(
            CanvasShortcutSection::Drawing,
            "Edit text, label or reference",
            "Enter",
        );
        add(
            CanvasShortcutSection::Drawing,
            "New line in text",
            "Shift+Enter",
        );
        add(
            CanvasShortcutSection::Drawing,
            "Draw or resize from center",
            &format!("{alt}+drag"),
        );
        add(
            CanvasShortcutSection::Drawing,
            "Constrain shape proportions",
            "Shift+drag",
        );
        add(
            CanvasShortcutSection::Drawing,
            "Resize image freely",
            "Shift+drag",
        );
        add(
            CanvasShortcutSection::Drawing,
            "Crop a screenshot",
            "Enter or double-click image",
        );
        add(
            CanvasShortcutSection::Drawing,
            "Crop from center",
            &format!("{alt}+drag handle"),
        );
        add(
            CanvasShortcutSection::Drawing,
            "Keep crop proportions",
            "Shift+drag handle",
        );
        add(
            CanvasShortcutSection::Drawing,
            "Slide image inside crop",
            "Drag image",
        );
        add(
            CanvasShortcutSection::Drawing,
            "Restore crop edge",
            "Double-click handle",
        );
        for (_, label, shortcut) in flip_shortcuts() {
            add(
                CanvasShortcutSection::Drawing,
                &format!("{label} on image"),
                &Self::binding(shortcut),
            );
        }
        add(
            CanvasShortcutSection::Drawing,
            "Leave arrow end free",
            &format!("{cmd} on release"),
        );
        add(
            CanvasShortcutSection::Selection,
            "Select all",
            &Self::command_key(Key::A),
        );
        add(
            CanvasShortcutSection::Selection,
            "Add or remove items",
            "Shift+click",
        );
        add(
            CanvasShortcutSection::Selection,
            "Select a group member",
            &format!("{cmd}+click"),
        );
        add(
            CanvasShortcutSection::Selection,
            "Box-select individual members",
            &format!("{cmd}+drag"),
        );
        add(
            CanvasShortcutSection::Selection,
            "Move selected items or bend",
            "Arrow keys",
        );
        add(
            CanvasShortcutSection::Selection,
            "Move in larger steps",
            "Shift+arrow keys",
        );
        add(
            CanvasShortcutSection::Selection,
            "Add a flowchart branch",
            &format!("{cmd}+Arrow"),
        );
        add(
            CanvasShortcutSection::Selection,
            "Branch with multiple children",
            &format!("Hold {cmd} and repeat an arrow"),
        );
        add(
            CanvasShortcutSection::Selection,
            "Duplicate while moving",
            &format!("{alt}+drag"),
        );
        add(
            CanvasShortcutSection::Selection,
            "Group",
            &Self::binding(GROUP_KEY),
        );
        add(
            CanvasShortcutSection::Selection,
            "Ungroup",
            &Self::binding(UNGROUP_KEY),
        );
        add(
            CanvasShortcutSection::Edit,
            "Copy",
            &Self::command_key(Key::C),
        );
        add(
            CanvasShortcutSection::Edit,
            "Copy as PNG",
            &Self::binding(COPY_IMAGE_KEY),
        );
        add(
            CanvasShortcutSection::Edit,
            "Cut",
            &Self::command_key(Key::X),
        );
        add(
            CanvasShortcutSection::Edit,
            "Paste image, text or elements",
            &Self::command_key(Key::V),
        );
        for command in CanvasStyleCommand::ALL {
            add(
                CanvasShortcutSection::Edit,
                command.name(),
                &Self::binding(command.shortcut()),
            );
        }
        add(
            CanvasShortcutSection::Edit,
            "Duplicate",
            &Self::command_key(Key::D),
        );
        add(
            CanvasShortcutSection::Edit,
            "Delete selection or bend",
            "Delete or Backspace",
        );
        add(
            CanvasShortcutSection::Edit,
            "Undo",
            &Self::command_key(Key::Z),
        );
        add(CanvasShortcutSection::Edit, "Redo", &Self::redo_keys());
        for (_, name, shortcut) in align_shortcuts() {
            if let Some(shortcut) = shortcut {
                add(
                    CanvasShortcutSection::Layout,
                    &format!("Align {}", name.to_ascii_lowercase()),
                    &Self::binding(shortcut),
                );
            }
        }
        for (_, name, key) in distribution_shortcuts() {
            add(CanvasShortcutSection::Layout, name, &Self::binding(key));
        }
        for (_, name, key) in layer_shortcuts() {
            add(CanvasShortcutSection::Layers, name, &Self::binding(key));
        }
        add(
            CanvasShortcutSection::View,
            "Pan",
            "Space+drag or middle drag",
        );
        add(
            CanvasShortcutSection::View,
            "Zoom at pointer",
            &format!("{cmd}+scroll"),
        );
        add(
            CanvasShortcutSection::View,
            "Zoom in or out",
            &format!(
                "{} / {}",
                Self::command_key(Key::Plus),
                Self::command_key(Key::Minus)
            ),
        );
        add(
            CanvasShortcutSection::View,
            "Reset zoom",
            &Self::command_key(Key::Num0),
        );
        add(
            CanvasShortcutSection::View,
            "Find in drawing",
            &Self::command_key(Key::F),
        );
        add(
            CanvasShortcutSection::View,
            "Next match",
            "Enter / Down in Find",
        );
        add(
            CanvasShortcutSection::View,
            "Previous match",
            "Shift+Enter / Up in Find",
        );
        add(CanvasShortcutSection::View, "Fit drawing", "Shift+1");
        add(CanvasShortcutSection::View, "Fit selection", "Shift+2");
        add(CanvasShortcutSection::View, "Zoom to selection", "Shift+3");
        for (command, shortcut) in CanvasFileCommand::shortcuts() {
            add(
                CanvasShortcutSection::View,
                &command.label(),
                &Self::binding(shortcut),
            );
        }
        add(
            CanvasShortcutSection::View,
            "Zen mode",
            &Self::binding(ZEN_KEY),
        );
        add(CanvasShortcutSection::View, "Keyboard shortcuts", "?");
        rows
    }

    pub(super) fn show(ui: &mut Ui, query: &mut String, items: &mut Vec<Self>) -> Response {
        let field = ui.add(
            TextEdit::singleline(query)
                .hint_text("Find an action or key")
                .desired_width(f32::INFINITY),
        );
        let mut scroll = ScrollArea::vertical()
            .id_salt("canvas-shortcut-results")
            .max_height((ui.ctx().content_rect().height() - 186.).clamp(66., 372.))
            .auto_shrink([false, false]);
        if field.changed() {
            *items = Self::search(query);
            scroll = scroll.vertical_scroll_offset(0.);
        }
        ui.add_space(4.);
        scroll.show(ui, |ui| {
            if items.is_empty() {
                ui.weak("No matching shortcuts");
                return;
            }
            let mut group = None;
            for item in items {
                if group != Some(item.section) {
                    group = Some(item.section);
                    ui.add_space(5.);
                    ui.strong(item.section.title());
                    ui.separator();
                }
                if ui.available_width() < 380. {
                    ui.label(&item.action);
                    ui.label(RichText::new(&item.keys).weak());
                    ui.add_space(4.);
                } else {
                    ui.horizontal(|ui| {
                        ui.label(&item.action);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(&item.keys).weak());
                        });
                    });
                }
            }
        });
        field
    }
}

cloud_terrastodon_registry::register_thing!(CanvasShortcut);
