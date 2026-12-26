use super::canvas_change::CanvasChange;
use super::canvas_editor::CanvasEditor;
use super::canvas_file_command::CanvasFileCommand;
use super::canvas_gesture::CanvasGesture;
use super::canvas_painter::CanvasPainter;
use super::canvas_style_command::CanvasStyleCommand;
use super::canvas_style_keys::CanvasStyleKeys;
use super::canvas_tool::CanvasTool;
use super::canvas_worker::CanvasWorker;
use crate::agent_chat::AgentChatAttachment;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasAlignment;
use cloud_terrastodon_excalidraw::CanvasBranchCount;
use cloud_terrastodon_excalidraw::CanvasBranchDirection;
use cloud_terrastodon_excalidraw::CanvasDistribution;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use cloud_terrastodon_excalidraw::CanvasImageFlip;
use cloud_terrastodon_excalidraw::CanvasLayerMove;
use eframe::egui::Event;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Modifiers;
use eframe::egui::Response;
use eframe::egui::Ui;

pub(super) const GROUP_KEY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::G);
pub(super) const UNGROUP_KEY: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::G);
pub(super) const COPY_IMAGE_KEY: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::SHIFT.plus(Modifiers::ALT), Key::C);
pub(super) const ZEN_KEY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::ALT, Key::Z);
pub(super) const ICON_KEY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::ALT, Key::Q);

fn help_key(key: Key, m: Modifiers) -> bool {
    !(m.command || m.ctrl || m.alt) && (key == Key::Questionmark || (m.shift && key == Key::Slash))
}

pub(super) fn group_shortcuts(doc: &CanvasDocument) -> [(CanvasAction, KeyboardShortcut, bool); 2] {
    let selection = doc.grouping();
    [
        (CanvasAction::Group, GROUP_KEY, selection.can_group()),
        (CanvasAction::Ungroup, UNGROUP_KEY, selection.can_ungroup()),
    ]
}

pub(super) fn branch_shortcuts() -> [(CanvasBranchDirection, &'static str, KeyboardShortcut); 4] {
    let with_command = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
    [
        (
            CanvasBranchDirection::Up,
            "Above",
            with_command(Key::ArrowUp),
        ),
        (
            CanvasBranchDirection::Right,
            "To the right",
            with_command(Key::ArrowRight),
        ),
        (
            CanvasBranchDirection::Down,
            "Below",
            with_command(Key::ArrowDown),
        ),
        (
            CanvasBranchDirection::Left,
            "To the left",
            with_command(Key::ArrowLeft),
        ),
    ]
}

fn branch_direction(key: Key, modifiers: Modifiers) -> Option<CanvasBranchDirection> {
    if !(modifiers.command || modifiers.ctrl) || modifiers.alt || modifiers.shift {
        return None;
    }
    branch_shortcuts()
        .into_iter()
        .find_map(|(direction, _, shortcut)| (shortcut.logical_key == key).then_some(direction))
}

pub(super) fn align_shortcuts() -> [(CanvasAlignment, &'static str, Option<KeyboardShortcut>); 6] {
    let shortcut = |key| {
        Some(KeyboardShortcut::new(
            Modifiers::COMMAND | Modifiers::SHIFT,
            key,
        ))
    };
    [
        (CanvasAlignment::Left, "Left", shortcut(Key::ArrowLeft)),
        (
            CanvasAlignment::HorizontalCenter,
            "Center horizontally",
            None,
        ),
        (CanvasAlignment::Right, "Right", shortcut(Key::ArrowRight)),
        (CanvasAlignment::Top, "Top", shortcut(Key::ArrowUp)),
        (CanvasAlignment::VerticalCenter, "Center vertically", None),
        (CanvasAlignment::Bottom, "Bottom", shortcut(Key::ArrowDown)),
    ]
}

pub(super) fn flip_shortcuts() -> [(CanvasImageFlip, &'static str, KeyboardShortcut); 2] {
    [
        (
            CanvasImageFlip::Horizontal,
            "Flip horizontal",
            KeyboardShortcut::new(Modifiers::SHIFT, Key::H),
        ),
        (
            CanvasImageFlip::Vertical,
            "Flip vertical",
            KeyboardShortcut::new(Modifiers::SHIFT, Key::V),
        ),
    ]
}

pub(super) fn distribution_shortcuts() -> [(CanvasDistribution, &'static str, KeyboardShortcut); 2]
{
    [
        (
            CanvasDistribution::Horizontal,
            "Distribute horizontally",
            KeyboardShortcut::new(Modifiers::ALT, Key::H),
        ),
        (
            CanvasDistribution::Vertical,
            "Distribute vertically",
            KeyboardShortcut::new(Modifiers::ALT, Key::V),
        ),
    ]
}

pub(super) fn layer_shortcuts() -> [(CanvasLayerMove, &'static str, KeyboardShortcut); 4] {
    let command = Modifiers::COMMAND;
    let end = command
        | if cfg!(target_os = "macos") {
            Modifiers::ALT
        } else {
            Modifiers::SHIFT
        };
    [
        (
            CanvasLayerMove::Front,
            "Bring to front",
            KeyboardShortcut::new(end, Key::CloseBracket),
        ),
        (
            CanvasLayerMove::Forward,
            "Bring forward",
            KeyboardShortcut::new(command, Key::CloseBracket),
        ),
        (
            CanvasLayerMove::Backward,
            "Send backward",
            KeyboardShortcut::new(command, Key::OpenBracket),
        ),
        (
            CanvasLayerMove::Back,
            "Send to back",
            KeyboardShortcut::new(end, Key::OpenBracket),
        ),
    ]
}

fn copy_image_key(key: Key, m: Modifiers) -> bool {
    key == COPY_IMAGE_KEY.logical_key && m.matches_exact(COPY_IMAGE_KEY.modifiers)
}

/// Some backends send a resolved command and its physical shortcut in either
/// order. Prefer the resolved command, except when a style chord supplies
/// the Alt modifier that the resolved event would lose.
/// Leave ordinary letters, releases and unrelated shortcuts for their owners.
fn resolve_clipboard_keys(events: &mut Vec<Event>) {
    let mut copy = false;
    let mut cut = false;
    let mut paste = false;
    let mut explicit_copy = false;
    let mut style_paste = false;
    for event in events.iter() {
        match CanvasStyleKeys::explicit(event) {
            Some(CanvasStyleCommand::Copy) => explicit_copy = true,
            Some(CanvasStyleCommand::Paste) => style_paste = true,
            None => {}
        }
        match event {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if copy_image_key(*key, *modifiers) => explicit_copy = true,
            Event::Copy => copy = true,
            Event::Cut => cut = true,
            Event::Paste(text) if !text.trim().is_empty() => paste = true,
            _ => {}
        }
    }
    // An empty Paste does not count as ordinary text, but still
    // accompanies a physical style shortcut on some backends.
    if !copy && !cut && !paste && !style_paste {
        return;
    }
    events.retain(|event| {
        if (explicit_copy && matches!(event, Event::Copy))
            || (style_paste && matches!(event, Event::Paste(_)))
        {
            return false;
        }
        let Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = event
        else {
            return true;
        };
        if modifiers.alt || !(modifiers.command || modifiers.ctrl) {
            return true;
        }
        match key {
            Key::C if !modifiers.shift => !copy,
            Key::X if !modifiers.shift => !cut,
            Key::V => !paste,
            _ => true,
        }
    });
}

impl CanvasEditor {
    pub fn keys(
        &mut self,
        ui: &Ui,
        response: &Response,
        surface: &CanvasPainter,
        worker: &CanvasWorker,
    ) {
        self.keys_with_fallback(ui, response, surface, worker, Self::paste_shortcut);
    }

    pub(super) fn keys_with_fallback(
        &mut self,
        ui: &Ui,
        response: &Response,
        surface: &CanvasPainter,
        worker: &CanvasWorker,
        fallback: impl FnOnce(&mut Self, &CanvasWorker, [f64; 2]),
    ) {
        if !response.has_focus() || self.dialog.is_some() || self.file_request.is_some() {
            self.style_keys = CanvasStyleKeys::default();
            return;
        }
        if response.gained_focus() {
            self.style_keys = CanvasStyleKeys::default();
            ui.input(|i| {
                // A tab can gain focus while Command and Alt are already down.
                if !i
                    .events
                    .iter()
                    .any(|event| matches!(event, Event::ModifiersChanged(_)))
                {
                    self.style_keys.modifiers_at_focus(i.modifiers);
                }
            });
        }
        let target = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|&p| surface.area.contains(p))
            .map_or(surface.view.center, |p| surface.world(p));
        // A selection can carry many source images. Transfer the clipboard
        // string to the worker instead of cloning every event in the frame.
        let events = ui.input_mut(|i| {
            resolve_clipboard_keys(&mut i.events);
            i.events
                .iter_mut()
                .filter_map(|e| match e {
                    Event::Paste(text) => Some(Event::Paste(std::mem::take(text))),
                    Event::Copy
                    | Event::Cut
                    | Event::Key { .. }
                    | Event::WindowFocused(false)
                    | Event::PointerButton { .. }
                    | Event::ModifiersChanged(_) => Some(e.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        });
        let text_paste = events
            .iter()
            .any(|e| matches!(e, Event::Paste(text) if !text.trim().is_empty()));
        let mut unmatched = AgentChatAttachment::take_paste_shortcut(ui, response.id);
        for mut event in events {
            if let Some(command) = self.style_keys.resolve(&mut event, &mut unmatched) {
                command.perform(self, ui);
                if let Event::Key { key, modifiers, .. } = event {
                    ui.input_mut(|i| i.consume_key(modifiers, key));
                }
                continue;
            }
            match event {
                Event::Copy => self.copy_selection(false),
                Event::Cut => self.copy_selection(true),
                Event::Paste(text) if !text.trim().is_empty() => {
                    if !self.ready_for_transfer() {
                        continue;
                    }
                    if self.busy
                        || text
                            .trim_start_matches('\u{feff}')
                            .trim_start()
                            .starts_with('{')
                    {
                        self.special(CanvasChange::PasteSelection(text, target));
                    } else {
                        self.act(CanvasAction::Text { at: target, text });
                    }
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    repeat,
                    physical_key,
                } => {
                    // egui-winit supplies the logical key first. On some
                    // layouts, a physical bracket is a zoom or edit key.
                    let binding = match key {
                        Key::OpenCurlyBracket => Key::OpenBracket,
                        Key::CloseCurlyBracket => Key::CloseBracket,
                        _ => key,
                    };
                    let repeatable = matches!(
                        binding,
                        Key::ArrowLeft
                            | Key::ArrowRight
                            | Key::ArrowUp
                            | Key::ArrowDown
                            | Key::Minus
                            | Key::Plus
                            | Key::Equals
                    );
                    // Each branch is an explicit key press. The OS can
                    // repeat held arrows faster than a user can count nodes.
                    if repeat && (!repeatable || branch_direction(binding, modifiers).is_some()) {
                        continue;
                    }
                    let find_open = self.find.open;
                    let was_zen = self.zen;
                    let mut handled = self.key(binding, modifiers, target, worker);
                    if !handled
                        && !repeat
                        && (modifiers.command || modifiers.ctrl)
                        && let Some(bracket @ (Key::OpenBracket | Key::CloseBracket)) = physical_key
                        && bracket != binding
                    {
                        // Retain the upstream physical shortcut only as a
                        // fallback for an unbound layout-specific symbol.
                        handled = self.key(bracket, modifiers, target, worker);
                    }
                    if !handled
                        && !repeat
                        && physical_key == Some(ZEN_KEY.logical_key)
                        && binding != ZEN_KEY.logical_key
                        && modifiers.matches_exact(ZEN_KEY.modifiers)
                    {
                        handled = self.key(ZEN_KEY.logical_key, modifiers, target, worker);
                    }
                    if handled {
                        ui.input_mut(|i| i.consume_key(modifiers, key));
                        // Keyboard commands run after navigation and Find are laid out.
                        if self.zen != was_zen || self.find.open != find_open || self.find.focusing
                        {
                            ui.ctx().request_repaint();
                        }
                        if self.dialog.is_some()
                            || self.find.focusing
                            || self.file_request.is_some()
                        {
                            return;
                        }
                    }
                }
                // A quick release and another key press can land in one frame.
                // Resolve in event order, before the next key sees the selection.
                Event::ModifiersChanged(m) if !m.command && !m.ctrl => {
                    self.handle_branch(ui, response, false);
                }
                Event::WindowFocused(false) => self.gesture = None,
                _ => {}
            }
        }
        // A text event can also originate from a menu or Shift+Insert.
        // Only consume the release for the focused editor. A later command
        // must never depend on the state of a previous paste gesture.
        if unmatched && !text_paste {
            fallback(self, worker, target);
        }
    }

    /// A held command key owns the pending row. A different direction
    /// starts over from the same selected source. Never publish a preview.
    fn preview_branch(&mut self, direction: CanvasBranchDirection) {
        let count = match &self.gesture {
            Some(CanvasGesture::Branch {
                direction: prior,
                count,
                ..
            }) if *prior == direction => match count.increment() {
                Ok(next) => next,
                Err(error) => {
                    self.error = Some(format!("{error:#}"));
                    return;
                }
            },
            _ => CanvasBranchCount::default(),
        };
        match self.doc.apply(&[CanvasAction::Branch { direction, count }]) {
            Ok(preview) => {
                self.gesture = Some(CanvasGesture::Branch {
                    direction,
                    count,
                    preview: Box::new(preview),
                })
            }
            Err(error) => {
                // A failed extension should leave the previous row available
                // to commit. Changing direction starts a fresh gesture.
                if !matches!(
                    &self.gesture,
                    Some(CanvasGesture::Branch { direction: prior, .. }) if *prior == direction
                ) {
                    self.gesture = None;
                }
                self.error = Some(format!("{error:#}"));
            }
        }
    }

    /// Keyboard releases are not pointer releases. Keep this gesture alive
    /// without a pointer position and cancel on focus or surface changes.
    pub(super) fn handle_branch(&mut self, ui: &Ui, response: &Response, held: bool) -> bool {
        let Some(CanvasGesture::Branch {
            direction, count, ..
        }) = &self.gesture
        else {
            return false;
        };
        let cancel = ui.input(|i| {
            !i.focused
                || i.pointer.any_pressed()
                || i.key_pressed(Key::Tab)
                || i.events
                    .iter()
                    .any(|event| matches!(event, Event::WindowFocused(false)))
        });
        if cancel || !response.has_focus() || self.busy || self.dialog.is_some() {
            self.gesture = None;
        } else if !held {
            let action = CanvasAction::Branch {
                direction: *direction,
                count: *count,
            };
            self.gesture = None;
            self.act(action);
        }
        true
    }

    fn key(&mut self, key: Key, m: Modifiers, at: [f64; 2], worker: &CanvasWorker) -> bool {
        let cmd = m.command || m.ctrl;
        if key == Key::Escape && matches!(self.gesture, Some(CanvasGesture::Branch { .. })) {
            self.gesture = None;
            return true;
        }
        if !self.busy
            && self.path.is_empty()
            && matches!(self.gesture, None | Some(CanvasGesture::Branch { .. }))
            && let Some(direction) = branch_direction(key, m)
            && self.doc.branch_source().is_some()
        {
            self.preview_branch(direction);
            return true;
        }
        // The drag owns its targets until release or cancellation.
        if self.editing_gesture() && key != Key::Escape {
            return false;
        }
        if cmd
            && self.can_start_input()
            && let Some(command) = CanvasFileCommand::pressed(key, m)
        {
            self.file_request = Some(command);
            return true;
        }
        let step = if m.shift { 10. } else { 1. };
        match key {
            Key::OpenBracket | Key::CloseBracket
                if cmd && self.path.is_empty() && !self.doc.selection.is_empty() =>
            {
                let mods = Modifiers { command: cmd, ..m };
                let Some((direction, _, _)) =
                    layer_shortcuts().into_iter().find(|(_, _, shortcut)| {
                        shortcut.logical_key == key && mods.matches_exact(shortcut.modifiers)
                    })
                else {
                    return false;
                };
                self.act(CanvasAction::Layer { direction });
            }
            _ if key == ZEN_KEY.logical_key && m.matches_exact(ZEN_KEY.modifiers) => {
                if self.can_change_layout() {
                    self.set_zen(!self.zen);
                }
            }
            _ if help_key(key, m) => self.shortcuts(),
            _ if copy_image_key(key, m) => self.copy_image(),
            _ if key == ICON_KEY.logical_key && m.alt && !cmd => self.icons(at),
            Key::H | Key::V
                if m.alt && !cmd && self.path.is_empty() && self.doc.can_distribute() =>
            {
                let Some((direction, _, _)) =
                    distribution_shortcuts()
                        .into_iter()
                        .find(|(_, _, shortcut)| {
                            shortcut.logical_key == key && m.matches_exact(shortcut.modifiers)
                        })
                else {
                    return false;
                };
                self.act(CanvasAction::Distribute { direction });
            }
            _ if m.alt => return false,
            Key::H | Key::V
                if m.shift
                    && !cmd
                    && self.path.is_empty()
                    && self.doc.selected_image().is_some() =>
            {
                if let Some((axis, _, _)) = flip_shortcuts()
                    .into_iter()
                    .find(|(_, _, shortcut)| shortcut.logical_key == key)
                {
                    self.act(CanvasAction::FlipImage { axis });
                }
            }
            Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown
                if cmd && m.shift && self.path.is_empty() && self.doc.can_align() =>
            {
                let mods = Modifiers { command: cmd, ..m };
                let Some((direction, _, _)) =
                    align_shortcuts().into_iter().find(|(_, _, shortcut)| {
                        shortcut.is_some_and(|shortcut| {
                            shortcut.logical_key == key && mods.matches_exact(shortcut.modifiers)
                        })
                    })
                else {
                    return false;
                };
                self.act(CanvasAction::Align { direction });
            }
            Key::G if cmd && self.path.is_empty() && !self.doc.selection.is_empty() => {
                let mods = Modifiers { command: cmd, ..m };
                let Some((action, _, _)) = group_shortcuts(&self.doc)
                    .into_iter()
                    .find(|(_, key, enabled)| *enabled && mods.matches_exact(key.modifiers))
                else {
                    return false;
                };
                self.act(action);
            }
            Key::Z if cmd && m.shift => self.history_action(CanvasHistoryAction::Redo),
            Key::Z if cmd => self.history_action(CanvasHistoryAction::Undo),
            Key::Y if cmd => self.history_action(CanvasHistoryAction::Redo),
            Key::C | Key::X if cmd && !m.shift && !self.doc.selection.is_empty() => {
                self.copy_selection(key == Key::X)
            }
            Key::F if cmd && !m.shift && !m.alt && self.can_start_input() => self.find.activate(),
            Key::A if cmd => self.act(CanvasAction::SelectAll),
            Key::D if cmd && !self.doc.selection.is_empty() => {
                self.act(CanvasAction::Duplicate { delta: [16., 16.] })
            }
            Key::V if cmd => self.paste(worker, at),
            Key::Equals | Key::Plus if cmd || m.shift => self.zoom(1.2, None),
            Key::Minus if cmd || m.shift => self.zoom(1. / 1.2, None),
            Key::Num0 if cmd || m.shift => self.zoom(1. / self.doc.viewport.zoom, None),
            Key::Enter if !self.path.is_empty() => self.end_path(!cmd),
            _ if cmd => return false,
            Key::Num1 if m.shift => self.act(CanvasAction::Fit {
                selection: false,
                zoom_in: false,
            }),
            Key::Num2 | Key::Num3 if m.shift => self.act(CanvasAction::Fit {
                selection: true,
                zoom_in: key == Key::Num3,
            }),
            Key::Escape => {
                if self.gesture.take().is_some() || self.crop.take().is_some() || self.clear_bend()
                {
                    return true;
                }
                if !self.path.is_empty() {
                    self.end_path(true);
                    return true;
                }
                if self.find.open {
                    self.find.dismiss();
                    return true;
                }
                if self.tool == CanvasTool::Select {
                    self.act(CanvasAction::Select { ids: Vec::new() });
                }
                self.tool = CanvasTool::Select;
            }
            Key::Enter => {
                return self.crop.take().is_some() || self.start_crop() || self.edit_text(at);
            }
            Key::Delete | Key::Backspace if !self.path.is_empty() => {
                self.path.pop();
            }
            Key::Delete | Key::Backspace if !self.doc.selection.is_empty() => {
                self.delete_selection();
            }
            Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown
                if !self.doc.selection.is_empty() =>
            {
                let delta = match key {
                    Key::ArrowLeft => [-step, 0.],
                    Key::ArrowRight => [step, 0.],
                    Key::ArrowUp => [0., -step],
                    _ => [0., step],
                };
                if let Some((index, [x, y])) = self.active_bend() {
                    self.act(CanvasAction::SetPoint {
                        index,
                        at: [x + delta[0], y + delta[1]],
                        bind: false,
                    });
                    self.select_bend(index);
                } else {
                    self.act(CanvasAction::Move { delta });
                }
            }
            Key::Q => self.locked = !self.locked,
            _ if !m.shift => {
                let Some(tool) = CanvasTool::shortcut(key) else {
                    return false;
                };
                self.choose(tool);
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            modifiers,
            repeat: false,
        }
    }

    #[test]
    fn resolved_clipboard_commands_take_precedence_in_both_orders() {
        for (key, command) in [
            (Key::C, Event::Copy),
            (Key::X, Event::Cut),
            (Key::V, Event::Paste("drawing".into())),
        ] {
            for modifiers in [Modifiers::CTRL, Modifiers::COMMAND] {
                let shortcut = press(key, modifiers);
                for mut events in [
                    vec![command.clone(), shortcut.clone()],
                    vec![shortcut.clone(), command.clone()],
                ] {
                    resolve_clipboard_keys(&mut events);
                    assert_eq!(events, std::slice::from_ref(&command));
                }
                let mut keys = vec![shortcut.clone()];
                resolve_clipboard_keys(&mut keys);
                assert_eq!(keys, [shortcut]);
            }
        }
    }

    #[test]
    fn copy_as_png_retains_the_chord_when_a_backend_also_reports_copy() {
        let key = press(Key::C, Modifiers::ALT | Modifiers::SHIFT);
        for mut events in [
            vec![Event::Copy, key.clone()],
            vec![key.clone(), Event::Copy],
        ] {
            resolve_clipboard_keys(&mut events);
            assert_eq!(events, std::slice::from_ref(&key));
        }
    }

    #[test]
    fn physical_paint_shortcuts_keep_their_modifiers_when_a_resolved_command_is_also_present() {
        for (key, event, expected) in [
            (
                Key::V,
                Event::Paste(String::new()),
                CanvasStyleCommand::Paste,
            ),
            (Key::C, Event::Copy, CanvasStyleCommand::Copy),
            (
                Key::V,
                Event::Paste("ordinary content".into()),
                CanvasStyleCommand::Paste,
            ),
        ] {
            let raw = press(key, Modifiers::CTRL | Modifiers::ALT);
            for mut events in [
                vec![event.clone(), raw.clone()],
                vec![raw.clone(), event.clone()],
            ] {
                resolve_clipboard_keys(&mut events);
                assert_eq!(events.len(), 1);
                let mut input = CanvasStyleKeys::default();
                let mut unmatched = false;
                assert_eq!(
                    input.resolve(&mut events[0], &mut unmatched),
                    Some(expected)
                );
            }
        }
    }

    #[test]
    fn held_style_paste_owns_its_release_once_including_resolved_repeats() {
        let chord = Modifiers::CTRL | Modifiers::ALT;
        let down = press(Key::V, chord);
        let mut repeat = down.clone();
        if let Event::Key { repeat, .. } = &mut repeat {
            *repeat = true;
        }
        let up = Event::Key {
            key: Key::V,
            physical_key: Some(Key::V),
            modifiers: Modifiers::NONE,
            pressed: false,
            repeat: false,
        };
        for start in [down, Event::Paste("clipboard".into())] {
            for held in [
                None,
                Some(repeat.clone()),
                Some(Event::Paste("clipboard".into())),
            ] {
                let mut keys = CanvasStyleKeys::default();
                let events = [Event::ModifiersChanged(chord), start.clone()]
                    .into_iter()
                    .chain(held)
                    .chain([Event::ModifiersChanged(Modifiers::NONE), up.clone()]);
                let mut unmatched = true;
                let commands = events
                    .filter_map(|mut event| {
                        let command = keys.resolve(&mut event, &mut unmatched);
                        if let Event::Paste(text) = event {
                            assert!(text.is_empty(), "style paste leaked ordinary text");
                        }
                        command
                    })
                    .collect::<Vec<_>>();
                assert_eq!(commands, [CanvasStyleCommand::Paste], "{start:?}");
                assert!(!unmatched, "style release leaked to screenshot paste");
            }
        }
    }

    #[test]
    fn unrelated_shortcuts_and_an_image_only_paste_still_reach_the_editor() {
        let events = vec![
            Event::Copy,
            press(Key::C, Modifiers::NONE),
            press(Key::C, Modifiers::CTRL | Modifiers::SHIFT),
            press(Key::X, Modifiers::CTRL),
            Event::Paste(String::new()),
            press(Key::V, Modifiers::CTRL),
        ];
        let mut resolved = events.clone();
        resolve_clipboard_keys(&mut resolved);
        assert_eq!(events, resolved);
    }
}
