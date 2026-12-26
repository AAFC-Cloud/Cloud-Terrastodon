use super::canvas_style_command::CanvasStyleCommand;
use eframe::egui::Event;
use eframe::egui::Key;
use eframe::egui::Modifiers;
use std::mem::take;

/// egui-winit 0.36 turns Command+C/V into Copy/Paste even with Alt held.
/// An image-only clipboard produces no Paste event or V press, just the
/// release. Keep only the focused gesture, including modifier-up order.
#[derive(Default)]
pub(super) struct CanvasStyleKeys {
    modifiers: Modifiers,
    possible_release: bool,
    pasted: bool,
}

impl CanvasStyleKeys {
    pub fn modifiers_at_focus(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.possible_release = Self::active(modifiers);
    }

    fn active(m: Modifiers) -> bool {
        m.alt && (m.command || m.ctrl)
    }

    pub fn explicit(event: &Event) -> Option<CanvasStyleCommand> {
        let Event::Key {
            key,
            pressed: true,
            modifiers,
            physical_key,
            ..
        } = event
        else {
            return None;
        };
        if !Self::active(*modifiers) {
            return None;
        }
        let code = physical_key.unwrap_or(*key);
        CanvasStyleCommand::ALL
            .into_iter()
            .find(|command| command.shortcut().logical_key == code)
    }

    pub fn resolve(
        &mut self,
        event: &mut Event,
        unmatched: &mut bool,
    ) -> Option<CanvasStyleCommand> {
        match event {
            Event::ModifiersChanged(next) => {
                let old = self.modifiers;
                if (next.alt && !old.alt)
                    || ((next.ctrl || next.command) && !(old.ctrl || old.command))
                    || (next.shift && !old.shift)
                {
                    self.possible_release = false;
                    self.pasted = false;
                }
                self.modifiers = *next;
                // A consumed Copy or Paste must stay consumed when Alt
                // goes up but Command remains down for a normal paste.
                self.possible_release |= !Self::active(old) && Self::active(*next);
            }
            Event::Key {
                key,
                physical_key,
                pressed: false,
                modifiers,
                ..
            } if *key == Key::V || *physical_key == Some(Key::V) => {
                let pending = take(&mut self.possible_release);
                let handled = take(&mut self.pasted);
                // The shared clipboard hook tracks logical V releases.
                if *key == Key::V && *unmatched && (handled || pending || Self::active(*modifiers))
                {
                    *unmatched = false;
                    return (!handled).then_some(CanvasStyleCommand::Paste);
                }
            }
            Event::Copy if Self::active(self.modifiers) => {
                self.possible_release = false;
                self.pasted = false;
                return Some(CanvasStyleCommand::Copy);
            }
            Event::Paste(text) if Self::active(self.modifiers) => {
                self.possible_release = false;
                // A held chord can produce repeated Paste events. Never
                // let their clipboard payload turn into ordinary text.
                text.clear();
                if !self.pasted {
                    self.pasted = true;
                    return Some(CanvasStyleCommand::Paste);
                }
            }
            Event::Key {
                pressed: true,
                repeat,
                ..
            } => {
                self.possible_release = false;
                let pressed_once = !*repeat;
                let command = Self::explicit(event);
                if pressed_once {
                    self.pasted = command == Some(CanvasStyleCommand::Paste);
                    return command;
                }
                if command != Some(CanvasStyleCommand::Paste) {
                    self.pasted = false;
                }
            }
            Event::WindowFocused(false) => *self = Self::default(),
            Event::Paste(_) | Event::Copy | Event::Cut | Event::PointerButton { .. } => {
                self.possible_release = false;
                self.pasted = false;
            }
            _ => {}
        }
        None
    }
}
