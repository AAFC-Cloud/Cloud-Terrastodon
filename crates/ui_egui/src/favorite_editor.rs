use crate::app::MyApp;
use crate::favorite_folder_tree::FavoriteFolderTree;
use cloud_terrastodon_shell::FavoriteFolderId;
use cloud_terrastodon_shell::FavoriteFormat;
use cloud_terrastodon_shell::FavoriteId;
use cloud_terrastodon_shell::NavigationAddress;
use eframe::egui::Button;
use eframe::egui::ComboBox;
use eframe::egui::Key;
use eframe::egui::Label;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::egui::text::CCursor;
use eframe::egui::text::CCursorRange;
use eyre::Result;

/// An editor owns its destination from the instant the action begins. It
/// never reads the current tab again to determine what will be saved.
#[derive(Clone)]
pub(crate) struct FavoriteEditor {
    pub id: Option<FavoriteId>,
    pub name: String,
    pub folder: FavoriteFolderId,
    pub revision: u64,
    address: Option<NavigationAddress>,
    alternate: Option<NavigationAddress>,
    text: String,
    pub full: bool,
    quick: Option<Box<Self>>,
    tree: FavoriteFolderTree,
    new_folder: Option<String>,
    focus: bool,
}

impl FavoriteEditor {
    pub fn new(
        id: Option<FavoriteId>,
        name: String,
        folder: FavoriteFolderId,
        revision: u64,
        address: Option<NavigationAddress>,
        alternate: Option<NavigationAddress>,
    ) -> Result<Self> {
        let full = address.is_none();
        let text = address
            .as_ref()
            .map(NavigationAddress::text)
            .transpose()?
            .unwrap_or_default();
        let alternate = alternate
            .or_else(|| address.as_ref()?.portable().map(NavigationAddress::Portal))
            .filter(|value| Some(value) != address.as_ref());
        Ok(Self {
            id,
            name,
            folder,
            revision,
            address,
            alternate,
            text,
            full,
            quick: None,
            tree: FavoriteFolderTree::default(),
            new_folder: None,
            focus: true,
        })
    }

    fn expand(&mut self) {
        if !self.full {
            self.quick = Some(Box::new(self.clone()));
            self.full = true;
        }
    }

    pub fn cancel(&mut self) -> bool {
        if let Some(quick) = self.quick.take() {
            *self = *quick;
            false
        } else {
            true
        }
    }

    fn change_address(&mut self, address: NavigationAddress) {
        if let Ok(text) = address.text() {
            let old = self.address.replace(address.clone());
            if old.as_ref().is_some_and(|previous| {
                FavoriteFormat::of(previous) != FavoriteFormat::of(&address)
            }) {
                self.alternate = old;
            }
            self.text = text;
        }
    }

    fn format_picker(&mut self, app: &MyApp, ui: &mut Ui) {
        let Some(address) = self.address.clone() else {
            return;
        };
        let format = FavoriteFormat::of(&address);
        ui.horizontal(|ui| {
            ui.label("Save as");
            for choice in [FavoriteFormat::Cli, FavoriteFormat::PortalUrl] {
                let other = self
                    .alternate
                    .clone()
                    .filter(|value| FavoriteFormat::of(value) == choice);
                let available =
                    other.is_some() || format == choice || choice == FavoriteFormat::Cli;
                if ui
                    .add_enabled(
                        available,
                        Button::selectable(format == choice, choice.label()),
                    )
                    .on_disabled_hover_text("This view has no equivalent portal link")
                    .clicked()
                    && format != choice
                {
                    if let Some(link) = other {
                        self.change_address(link);
                    } else {
                        self.expand();
                    }
                }
            }
        });
        let Some(address) = self.address.clone() else {
            return;
        };
        ui.add(
            Label::new(eframe::egui::RichText::new(app.favorite_scope_label(&address)).weak())
                .truncate(),
        )
        .on_hover_text(address.scope_label());
        let pinned = address.authentication();
        if self.full && (pinned.is_some() || matches!(address, NavigationAddress::Portal(_))) {
            ui.menu_button(
                if pinned.is_some() {
                    "Change account"
                } else {
                    "Pin to account"
                },
                |ui| {
                    let accounts = app.location_accounts(&address);
                    if accounts.is_empty() {
                        ui.label("No eligible account. Sign in from Accounts.");
                    }
                    for (scope, label) in accounts {
                        let pinned = app
                            .loaded_location_project(&address, scope)
                            .and_then(|project| address.with_scope(scope, project));
                        if ui
                            .add_enabled(
                                pinned.is_ok(),
                                Button::selectable(address.authentication() == Some(scope), label)
                                    .truncate(),
                            )
                            .on_disabled_hover_text(pinned.as_ref().err().map_or_else(
                                || "Open the portal link first to resolve its project.".to_owned(),
                                ToString::to_string,
                            ))
                            .clicked()
                            && let Ok(pinned) = pinned
                        {
                            self.change_address(pinned);
                            ui.close();
                        }
                    }
                },
            );
        }
    }

    fn folder_picker(&mut self, ui: &mut Ui, app: &MyApp) {
        let library = &app.favorites.library;
        ui.label("Folder");
        if self.full {
            if let Some(folder) = self.tree.show(ui, library, Some(self.folder), 160., None) {
                self.folder = folder;
            }
            if let Some(name) = &mut self.new_folder {
                ui.horizontal(|ui| {
                    ui.label("New subfolder");
                    ui.text_edit_singleline(name);
                });
                if ui.small_button("Use existing folder").clicked() {
                    self.new_folder = None;
                }
            } else if ui.button("New folder").clicked() {
                self.new_folder = Some(String::new());
            }
        } else {
            ComboBox::from_id_salt("favorite-folder")
                .width(ui.available_width())
                .selected_text(library.path(self.folder))
                .show_ui(ui, |ui| {
                    let mut shown = Vec::new();
                    for folder in app
                        .favorites
                        .preferences
                        .recent
                        .iter()
                        .copied()
                        .chain(FavoriteFolderId::ROOTS)
                    {
                        if library.folder(folder).is_some() && !shown.contains(&folder) {
                            shown.push(folder);
                            let path = library.path(folder);
                            let label = if self.folder == folder {
                                format!("✓ {path}")
                            } else {
                                path
                            };
                            if ui
                                .selectable_value(&mut self.folder, folder, label)
                                .clicked()
                            {
                                ui.close();
                            }
                        }
                    }
                    ui.separator();
                    if ui.button("Choose another folder…").clicked() {
                        self.expand();
                        ui.close();
                    }
                });
        }
    }

    pub fn show(&mut self, app: &mut MyApp, ui: &mut Ui) -> bool {
        ui.spacing_mut().item_spacing.y = 6.;
        // Let More and conflict details grow beyond the previous quick
        // editor's height. Shrink back to the content on tall displays.
        let height = (ui.ctx().content_rect().height() - 48.).max(60.);
        ScrollArea::vertical()
            .min_scrolled_height(height)
            .max_height(height)
            .show(ui, |ui| self.contents(app, ui))
            .inner
    }

    fn contents(&mut self, app: &mut MyApp, ui: &mut Ui) -> bool {
        ui.set_width(
            (if self.full { 480.0_f32 } else { 345.0_f32 })
                .min((ui.ctx().content_rect().width() - 30.).max(1.)),
        );
        let mut cancel = false;
        ui.horizontal(|ui| {
            ui.heading(if self.id.is_some() {
                "Edit favorite"
            } else {
                "Add favorite"
            });
            ui.with_layout(
                eframe::egui::Layout::right_to_left(eframe::egui::Align::Center),
                |ui| {
                    cancel = ui.button("×").on_hover_text("Close").clicked();
                },
            );
        });
        ui.label("Name");
        let mut name = TextEdit::singleline(&mut self.name)
            .desired_width(f32::INFINITY)
            .show(ui);
        if self.focus {
            self.focus = false;
            name.response.request_focus();
            name.state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(0),
                CCursor::new(self.name.chars().count()),
            )));
            name.state.store(ui.ctx(), name.response.id);
        }
        let mut enter = name.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if self.full {
            ui.label("Address");
            let edit = ui.add(
                TextEdit::singleline(&mut self.text)
                    .desired_width(f32::INFINITY)
                    .hint_text("ct … or https://…"),
            );
            enter |= edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if edit.changed() {
                self.address = app.parse_location(&self.text).ok();
                self.alternate = self
                    .address
                    .as_ref()
                    .and_then(NavigationAddress::portable)
                    .map(NavigationAddress::Portal)
                    .filter(|value| Some(value) != self.address.as_ref());
            }
            if self.address.is_none() && !self.text.is_empty() {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    "Enter a supported, fully scoped location.",
                );
            }
        } else {
            ui.add(Label::new(&self.text).truncate())
                .on_hover_text(&self.text);
        }
        self.format_picker(app, ui);
        self.folder_picker(ui, app);
        let stale = app.favorites.library.revision() != self.revision;
        if stale {
            ui.label("Favorites changed. Review the current entry before applying your draft.");
            let library = &app.favorites.library;
            let mut can_reapply = true;
            if let Some(id) = self.id {
                if let Ok(row) = library.row(id.into()) {
                    let current = format!("{} / {}", row.path, row.name);
                    ui.add(Label::new(&current).truncate())
                        .on_hover_text(current);
                    if let Some(address) = row.address {
                        ui.add(Label::new(&address).truncate())
                            .on_hover_text(address);
                    }
                } else {
                    ui.label("This favorite was deleted. Save another copy to keep your draft.");
                    can_reapply = false;
                }
            }
            if library.folder(self.folder).is_none() {
                ui.label("The destination folder was deleted. Choose another folder.");
                can_reapply = false;
            }
            if can_reapply && ui.button("Use the current revision").clicked() {
                self.revision = library.revision();
            }
        }
        let duplicate = self.address.as_ref().and_then(|address| {
            app.favorites.library.matches(address).iter().find(|id| {
                Some(**id) != self.id
                    && app.favorites.library.parent((**id).into()) == Some(self.folder)
            })
        });
        if duplicate.is_some() && self.new_folder.is_none() {
            ui.label("This folder already contains that location.");
        }
        let valid = !stale
            && app.favorites.can_edit()
            && self.address.is_some()
            && !self.name.trim().is_empty()
            && app.favorites.library.folder(self.folder).is_some()
            && self
                .new_folder
                .as_ref()
                .map_or(duplicate.is_none(), |name| !name.trim().is_empty());
        if self.id.is_some() && ui.small_button("Save another copy").clicked() {
            self.id = None;
            self.focus = true;
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if !self.full && ui.button("More…").clicked() {
                self.expand();
            }
            if self.full && ui.button("Cancel").clicked() {
                cancel = true;
            }
            if let Some(id) = self.id
                && ui
                    .add_enabled(!stale && app.favorites.can_edit(), Button::new("Remove"))
                    .clicked()
            {
                app.change_favorites(ui.ctx(), move |lib| lib.remove(&[id.into()], false));
            }
            if (ui
                .add_enabled(
                    valid,
                    Button::new(if self.full { "Save" } else { "Done" })
                        .fill(ui.visuals().selection.bg_fill),
                )
                .clicked()
                || enter && valid)
                && let Some(address) = self.address.clone()
            {
                let folder = self.folder;
                let new_folder = self.new_folder.clone();
                let id = self.id;
                let name = self.name.clone();
                app.change_favorites_with_destination(ui.ctx(), move |library| {
                    let created;
                    let (library, folder) = if let Some(name) = new_folder {
                        let (draft, child) = library.add_folder(folder, &name)?;
                        created = draft;
                        (&created, child)
                    } else {
                        (library, folder)
                    };
                    let saved = if let Some(id) = id {
                        library.edit(id, folder, &name, address)?
                    } else {
                        library.add(folder, &name, address)?.0
                    };
                    Ok((saved, Some(folder)))
                });
            }
        });
        cancel && self.cancel()
    }
}
