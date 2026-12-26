use super::canvas_keyboard::GROUP_KEY;
use super::canvas_keyboard::ICON_KEY;
use super::canvas_keyboard::UNGROUP_KEY;
use super::canvas_keyboard::align_shortcuts;
use super::canvas_keyboard::distribution_shortcuts;
use super::canvas_keyboard::layer_shortcuts;
use super::canvas_tool::CanvasTool;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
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
    pub section: String,
    pub action: String,
    pub keys: String,
}

impl CanvasShortcut {
    pub fn search(query: &str) -> Vec<Self> {
        let query = query.to_ascii_lowercase();
        let mut rows = Vec::new();
        let mut add = |section: &str, action: &str, keys: &str| {
            if !query.is_empty() {
                let all = format!("{section} {action} {keys}").to_ascii_lowercase();
                if !query.split_whitespace().all(|word| all.contains(word)) {
                    return;
                }
            }
            rows.push(Self {
                section: section.to_owned(),
                action: action.to_owned(),
                keys: keys.to_owned(),
            });
        };
        let mac = cfg!(target_os = "macos");
        let modifier = |m| ModifierNames::NAMES.format(&m, mac);
        let binding = |s: KeyboardShortcut| {
            let name = match s.logical_key {
                Key::OpenBracket | Key::CloseBracket => s.logical_key.symbol_or_name(),
                key => key.name(),
            };
            format!("{}+{name}", modifier(s.modifiers))
        };
        let cmd = modifier(Modifiers::COMMAND);
        let alt = modifier(Modifiers::ALT);
        for (_, name, keys) in CanvasTool::ITEMS {
            add("Tools", name, &CanvasTool::key_names(keys));
        }
        add("Tools", "Insert CT icon", &binding(ICON_KEY));
        add("Tools", "Keep drawing with this tool", "Q");
        add("Drawing", "Toggle curved arrow", "A with Arrow active");
        add("Drawing", "Finish a path", "Enter or double-click");
        add("Drawing", "Remove last point", "Backspace");
        add("Drawing", "Edit text, label or reference", "Enter");
        add("Drawing", "New line in text", "Shift+Enter");
        add(
            "Drawing",
            "Draw or resize from center",
            &format!("{alt}+drag"),
        );
        add("Drawing", "Constrain shape proportions", "Shift+drag");
        add("Drawing", "Resize image freely", "Shift+drag");
        add(
            "Drawing",
            "Leave arrow end free",
            &format!("{cmd} on release"),
        );
        add("Selection", "Select all", &format!("{cmd}+A"));
        add("Selection", "Add or remove items", "Shift+click");
        add(
            "Selection",
            "Select a group member",
            &format!("{cmd}+click"),
        );
        add(
            "Selection",
            "Box-select individual members",
            &format!("{cmd}+drag"),
        );
        add("Selection", "Move selected items or bend", "Arrow keys");
        add("Selection", "Move in larger steps", "Shift+arrow keys");
        add(
            "Selection",
            "Duplicate while moving",
            &format!("{alt}+drag"),
        );
        add("Selection", "Group", &binding(GROUP_KEY));
        add("Selection", "Ungroup", &binding(UNGROUP_KEY));
        add("Edit", "Copy", &format!("{cmd}+C"));
        add("Edit", "Cut", &format!("{cmd}+X"));
        add("Edit", "Paste image, text or elements", &format!("{cmd}+V"));
        add("Edit", "Duplicate", &format!("{cmd}+D"));
        add("Edit", "Delete selection or bend", "Delete or Backspace");
        add("Edit", "Undo", &format!("{cmd}+Z"));
        add("Edit", "Redo", &format!("{cmd}+Shift+Z / {cmd}+Y"));
        for (_, name, shortcut) in align_shortcuts() {
            if let Some(shortcut) = shortcut {
                add(
                    "Layout",
                    &format!("Align {}", name.to_ascii_lowercase()),
                    &binding(shortcut),
                );
            }
        }
        for (_, name, key) in distribution_shortcuts() {
            add("Layout", name, &binding(key));
        }
        for (_, name, key) in layer_shortcuts() {
            add("Layers", name, &binding(key));
        }
        add("View", "Pan", "Space+drag or middle drag");
        add("View", "Zoom at pointer", &format!("{cmd}+scroll"));
        add("View", "Zoom in or out", &format!("{cmd}++ / {cmd}+−"));
        add("View", "Reset zoom", &format!("{cmd}+0"));
        add("View", "Fit drawing", "Shift+1");
        add("View", "Fit selection", "Shift+2");
        add("View", "Zoom to selection", "Shift+3");
        add("View", "Keyboard shortcuts", "?");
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
            let mut group = "";
            for item in items {
                if group != item.section {
                    group = &item.section;
                    ui.add_space(5.);
                    ui.strong(group);
                    ui.separator();
                }
                if ui.available_width() < 380. {
                    ui.label(&item.action);
                    ui.label(RichText::new(&item.keys).weak());
                    ui.add_space(4.);
                } else {
                    ui.horizontal(|ui| {
                        ui.label(&item.action);
                        ui.with_layout(
                            eframe::egui::Layout::right_to_left(eframe::egui::Align::Center),
                            |ui| {
                                ui.label(RichText::new(&item.keys).weak());
                            },
                        );
                    });
                }
            }
        });
        field
    }
}

cloud_terrastodon_registry::register_thing!(CanvasShortcut);
