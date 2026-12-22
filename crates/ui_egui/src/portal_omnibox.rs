use crate::background_load::launch;
use crate::background_load::receive;
use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::portal_page::PortalPage;
use crate::portal_tab_target::PortalTabTarget;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
use cloud_terrastodon_shell::OperationAddress;
use cloud_terrastodon_shell::host_catalogue_enabled;
use cloud_terrastodon_shell::mod_store;
use cloud_terrastodon_shell::with_display_catalogue;
use eframe::egui::Align;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::Margin;
use eframe::egui::Modifiers;
use eframe::egui::TextEdit;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::text::CCursor;
use eframe::egui::text::CCursorRange;
use eframe::egui::text_edit::TextEditOutput;
use eyre::Result;
use eyre::WrapErr;
use std::io;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::Receiver;

pub(crate) const OMNIBOX_CONTENT_HEIGHT: f32 = 26.0;
type ParsedPage = Option<(OperationAddress, String)>;
type PageParse = Arc<Mutex<Option<Receiver<Result<ParsedPage>>>>>;

/// A tab's uncommitted address edit. Resource filters only change on submission.
#[derive(Clone, Default)]
pub(crate) struct PortalOmnibox {
    pub draft: Option<String>,
    pub studio: bool,
    pub error: Option<String>,
    focus: bool,
    select_all: bool,
    explicit_command: bool,
    pending: Option<PageParse>,
}

impl PortalOmnibox {
    /// Explicit address shortcuts can temporarily reveal a hidden address bar.
    pub fn editing(&self) -> bool {
        self.focus || self.draft.is_some()
    }

    pub fn shortcuts(&mut self, ui: &Ui) {
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let command = Modifiers::CTRL | Modifiers::SHIFT;
        ui.input_mut(|input| {
            if input.consume_key(command, Key::P) {
                self.start_draft("> ");
            } else if input.consume_key(command, Key::N) {
                self.start_draft("? ");
            } else if !input.modifiers.shift && input.consume_key(Modifiers::CTRL, Key::K) {
                self.start_draft("");
            } else if input.consume_key(Modifiers::CTRL, Key::L) {
                if self.studio {
                    self.toggle_studio(None);
                }
                self.focus = true;
                self.select_all = true;
            }
        });
    }

    fn start_draft(&mut self, text: &str) {
        *self = Self {
            draft: Some(text.into()),
            focus: true,
            ..Self::default()
        };
    }

    pub fn command(&self) -> Option<&str> {
        let text = self.draft.as_deref()?.trim();
        if self.studio {
            Some(text)
        } else {
            text.strip_prefix('>').map(str::trim_start)
        }
    }

    pub fn search(&self) -> String {
        let text = self.draft.as_deref().unwrap_or_default().trim();
        text.strip_prefix('?')
            .unwrap_or(text)
            .trim_start()
            .to_owned()
    }

    pub fn toggle_studio(&mut self, expression: Option<String>) {
        self.pending = None;
        self.draft = if self.studio {
            self.draft.take().and_then(|text| {
                let flat = text.lines().collect::<Vec<_>>().join(" ");
                if flat.trim().is_empty() {
                    None
                } else if self.explicit_command {
                    Some(format!("> {flat}"))
                } else {
                    Some(flat)
                }
            })
        } else {
            self.explicit_command =
                self.command().is_some() || (self.draft.is_none() && expression.is_some());
            self.command()
                .map(str::to_owned)
                .or_else(|| self.draft.take())
                .or(expression)
        };
        self.studio = !self.studio;
        self.error = None;
        self.focus = true;
        self.select_all = false;
    }

    /// Resolve only on submission. A literal '?' search bypasses command discovery.
    pub fn submission(&mut self, ui: &Ui, submit: bool) -> Option<(PortalTabTarget, String)> {
        let text = self.draft.as_deref()?.trim();
        let explicit = self.command();
        if submit && self.pending.is_none() {
            if text.starts_with('?') || (explicit.is_none() && text.is_empty()) {
                return Some((PortalTabTarget::Page(PortalPage::Resources), self.search()));
            }
            let command = explicit.is_some() || text.starts_with("ct ") || text.contains('|');
            let source = explicit.unwrap_or(text).to_owned();
            self.pending = Some(Arc::new(Mutex::new(Some(launch(ui, move || {
                // Load the catalogue separately so a failed read cannot be
                // mistaken for a resource name. Only unrecognized bare input
                // may fall back to search. Keep page admission errors visible.
                let catalogue = host_catalogue_enabled()
                    .then(|| mod_store()?.snapshot().map(Arc::new))
                    .transpose()
                    .wrap_err("Could not load the mod catalogue")?;
                with_display_catalogue(catalogue, || {
                    match OperationAddress::parse_with_owner(&source) {
                        Ok(page) => Ok(Some(page)),
                        Err(error)
                            if !command
                                && !error.is::<io::Error>()
                                && source.parse::<CloudTerrastodonShellExpression>().is_err() =>
                        {
                            Ok(None)
                        }
                        Err(error) => Err(error),
                    }
                })
            })))));
            return None;
        }
        let result = receive(
            &mut *self
                .pending
                .as_ref()?
                .lock()
                .unwrap_or_else(|e| e.into_inner()),
        )?;
        self.pending = None;
        match result {
            Ok(Some((address, owner))) => Some((
                PortalTabTarget::Operation {
                    owner,
                    address: Box::new(address),
                },
                String::new(),
            )),
            Err(error) => {
                self.error = Some(format!("{error:#}"));
                None
            }
            Ok(None) => Some((PortalTabTarget::Page(PortalPage::Resources), self.search())),
        }
    }

    pub fn with_toolbar<T>(
        &mut self,
        ui: &mut Ui,
        id: Id,
        row: impl FnOnce(&mut Ui, &mut Self) -> (T, bool),
    ) -> (T, bool) {
        let (action, submit) = row(ui, self);
        let studio_submit = self.studio && ui.push_id(id, |ui| self.show_studio(ui)).inner;
        (action, submit || studio_submit)
    }

    pub fn show_studio(&mut self, ui: &mut Ui) -> bool {
        let id = ui.make_persistent_id("studio-expression");
        if self.escape(ui, id) {
            return false;
        }
        let submit = ui.memory(|m| m.has_focus(id))
            && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter));
        let text = self.draft.get_or_insert_default();
        let mut output = TextEdit::multiline(text)
            .id(id)
            .code_editor()
            .desired_rows(5)
            .desired_width(f32::INFINITY)
            .show(ui);
        let len = text.chars().count();
        self.apply_focus(ui, &mut output, len);
        if output.response.changed() {
            self.pending = None;
            self.error = None;
        }
        ui.button("Open expression (Ctrl+Enter)").clicked() || submit
    }

    fn escape(&mut self, ui: &Ui, id: Id) -> bool {
        if ui.memory(|m| m.has_focus(id) || m.had_focus_last_frame(id))
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            ui.memory_mut(|m| m.surrender_focus(id));
            *self = Self::default();
            return true;
        }
        false
    }

    fn apply_focus(&mut self, ui: &Ui, output: &mut TextEditOutput, len: usize) {
        if self.focus {
            output.response.request_focus();
            let start = if self.select_all { 0 } else { len };
            output.state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(start),
                CCursor::new(len),
            )));
            std::mem::take(&mut output.state).store(ui.ctx(), output.response.id);
            self.focus = false;
            self.select_all = false;
            ui.ctx().request_repaint();
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        address: &str,
        tooltip: &str,
        monospace: bool,
        search: &str,
    ) -> bool {
        let id = ui.make_persistent_id("portal-omnibox");
        let escaped = self.escape(ui, id);
        // Keep a literal search round-trippable when the user edits it again.
        let mut text = self.draft.clone().unwrap_or_else(|| {
            if search.is_empty() {
                address.to_owned()
            } else if search.starts_with(['>', '?']) {
                format!("? {search}")
            } else {
                search.to_owned()
            }
        });
        let mut output = TextEdit::singleline(&mut text)
            .id(id)
            .hint_text("Enter an expression, > for a command or ? to search")
            .font(if monospace && self.draft.is_none() && search.is_empty() {
                TextStyle::Monospace
            } else {
                TextStyle::Body
            })
            .frame(Frame::NONE)
            .margin(Margin::symmetric(2, 0))
            .vertical_align(Align::Center)
            .desired_width(ui.available_width())
            .min_size(Vec2::new(0.0, OMNIBOX_CONTENT_HEIGHT))
            .show(ui);
        if output.response.changed() {
            self.pending = None;
            self.error = None;
            self.draft = Some(text.clone());
        } else if !self.focus && output.response.gained_focus() && self.draft.is_none() {
            self.focus = true;
            self.select_all = true;
        }
        if self.focus
            && self.draft.is_none()
            && !PortalNavigationPreferences::load(ui.ctx()).address
        {
            self.draft = Some(text.clone());
        }
        self.apply_focus(ui, &mut output, text.chars().count());
        let submitted = !escaped
            && self.draft.is_some()
            && output.response.lost_focus()
            && ui.input(|i| i.key_pressed(Key::Enter));
        if submitted {
            // The tab changes on success. Keep an invalid command editable
            // so Escape can still dismiss it after a failed submission.
            output.response.request_focus();
        }
        if !output.response.has_focus() {
            output.response.response.tooltip_above(format!("{tooltip}\nCtrl+L  Select address\nCtrl+Shift+P  Command (>)\nCtrl+Shift+N  Search (?)"));
        }
        submitted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            modifiers,
            physical_key: None,
            pressed: true,
            repeat: false,
        }
    }

    fn frame(ctx: &Context, bar: &mut PortalOmnibox, events: Vec<Event>) -> bool {
        let mut submit = false;
        let mut output = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                bar.shortcuts(ui);
                submit = if bar.studio {
                    bar.show_studio(ui)
                } else {
                    bar.show(
                        ui,
                        "ct az resource list",
                        "Resources",
                        true,
                        "existing filter",
                    )
                };
            },
        );
        output.textures_delta.clear();
        submit
    }

    #[test]
    fn clicking_the_address_selects_it_for_replacement() {
        let ctx = Context::default();
        let mut bar = PortalOmnibox::default();
        frame(&ctx, &mut bar, vec![]);
        let pos = Pos2::new(65.0, 15.0);
        for pressed in [true, false] {
            assert!(!frame(
                &ctx,
                &mut bar,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE
                    },
                ]
            ));
        }
        assert!(!frame(&ctx, &mut bar, vec![Event::Text("network".into())]));
        assert_eq!(bar.search(), "network");
    }

    #[test]
    fn explicit_command_and_literal_search_prefixes() {
        let mut bar = PortalOmnibox::default();
        for (text, query) in [
            ("ct help list", "ct help list"),
            ("help list | count", "help list | count"),
            ("? > literal", "> literal"),
            ("?storage", "storage"),
        ] {
            bar.start_draft(text);
            assert_eq!(bar.command(), None);
            assert_eq!(bar.search(), query);
        }
        bar.start_draft("  >help list | count");
        assert_eq!(bar.command(), Some("help list | count"));
    }

    #[test]
    fn command_shortcut_preserves_prefix_and_escape_discards_the_draft() {
        let ctx = Context::default();
        let mut bar = PortalOmnibox::default();
        assert!(!frame(
            &ctx,
            &mut bar,
            vec![key(Key::P, Modifiers::CTRL | Modifiers::SHIFT)]
        ));
        assert_eq!(bar.draft.as_deref(), Some("> "));
        assert!(!frame(
            &ctx,
            &mut bar,
            vec![Event::Text("help list".into())]
        ));
        assert_eq!(bar.command(), Some("help list"));
        assert!(!frame(
            &ctx,
            &mut bar,
            vec![key(Key::Escape, Modifiers::NONE)]
        ));
        assert!(bar.draft.is_none());
    }

    #[test]
    fn select_all_and_blank_search_wait_for_enter_even_on_paste() {
        let ctx = Context::default();
        let mut bar = PortalOmnibox::default();
        assert!(!frame(&ctx, &mut bar, vec![key(Key::L, Modifiers::CTRL)]));
        assert!(!frame(
            &ctx,
            &mut bar,
            vec![Event::Paste("> help list | count".into())]
        ));
        assert_eq!(bar.command(), Some("help list | count"));
        assert!(frame(
            &ctx,
            &mut bar,
            vec![key(Key::Enter, Modifiers::NONE)]
        ));
        assert!(!frame(
            &ctx,
            &mut bar,
            vec![key(Key::N, Modifiers::CTRL | Modifiers::SHIFT)]
        ));
        assert_eq!(bar.command(), Some("help list | count"));
        frame(&ctx, &mut bar, vec![key(Key::Escape, Modifiers::NONE)]);
        assert!(!frame(
            &ctx,
            &mut bar,
            vec![key(Key::N, Modifiers::CTRL | Modifiers::SHIFT)]
        ));
        assert_eq!(bar.draft.as_deref(), Some("? "));
        assert!(!frame(&ctx, &mut bar, vec![Event::Text("storage".into())]));
        assert!(frame(
            &ctx,
            &mut bar,
            vec![key(Key::Enter, Modifiers::NONE)]
        ));
        assert_eq!(bar.search(), "storage");
    }

    #[test]
    fn studio_preserves_search_and_sits_below_controls() {
        let ctx = Context::default();
        let mut bar = PortalOmnibox::default();
        bar.toggle_studio(None);
        let mut bottom = 0.;
        let mut out = ctx.run_ui(Default::default(), |ui| {
            bar.with_toolbar(ui, Id::new("test"), |ui, _| {
                bottom = ui.button("Studio").rect.bottom();
                ((), false)
            });
        });
        out.textures_delta.clear();
        let editor = ctx
            .read_response(ctx.memory(|m| m.focused()).unwrap())
            .unwrap();
        assert!(editor.rect.top() >= bottom);
        bar.toggle_studio(None);
        assert!(bar.draft.is_none());
        bar.start_draft("storage");
        bar.toggle_studio(None);
        bar.draft = Some("storage\r\naccount".into());
        bar.toggle_studio(None);
        assert_eq!(bar.draft.as_deref(), Some("storage account"));
    }

    #[tokio::test]
    async fn bare_expression_opens_without_studio() {
        use std::time::Duration;
        let ctx = Context::default();
        let mut bar = PortalOmnibox::default();
        bar.start_draft("echo hello");
        let mut submit = true;
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let mut result = None;
                let mut output = ctx.run_ui(Default::default(), |ui| {
                    result = bar.submission(ui, submit);
                    submit = false;
                });
                output.textures_delta.clear();
                if let Some(page) = result {
                    let PortalTabTarget::Operation { address, .. } = page.0 else {
                        panic!("A bare expression was treated as a search");
                    };
                    assert_eq!(address.operation(), "echo hello");
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }

    #[test]
    fn a_failed_background_read_cannot_turn_into_a_search() {
        use std::sync::mpsc;
        let ctx = Context::default();
        let mut bar = PortalOmnibox::default();
        bar.start_draft("storage");
        let (sender, receiver) = mpsc::channel();
        bar.pending = Some(Arc::new(Mutex::new(Some(receiver))));
        sender
            .send(Err(
                eyre::eyre!("access denied").wrap_err("reading mod catalogue")
            ))
            .unwrap();
        ctx.run_ui(Default::default(), |ui| {
            assert!(bar.submission(ui, false).is_none());
            assert!(
                bar.error
                    .as_deref()
                    .is_some_and(|error| error.contains("access denied"))
            );
            bar.start_draft("? echo hello");
            let (page, search) = bar.submission(ui, true).unwrap();
            assert_eq!(page, PortalTabTarget::Page(PortalPage::Resources));
            assert_eq!(search, "echo hello");
        })
        .textures_delta
        .clear();
    }

    #[test]
    fn studio_submits_with_ctrl_enter_without_inserting_a_newline() {
        let ctx = Context::default();
        let mut bar = PortalOmnibox::default();
        bar.start_draft("> help list");
        bar.toggle_studio(None);
        assert!(!frame(&ctx, &mut bar, vec![]));
        assert!(frame(
            &ctx,
            &mut bar,
            vec![key(Key::Enter, Modifiers::CTRL)]
        ));
        assert_eq!(bar.draft.as_deref(), Some("help list"));
    }
}
