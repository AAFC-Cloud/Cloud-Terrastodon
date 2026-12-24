use crate::format_timestamp;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table_row_details::ReflectedTableRowDetails;
use crate::reflected_value::ReflectedValue;
use cloud_terrastodon_ctmp::Command;
use cloud_terrastodon_ctmp::Output;
use cloud_terrastodon_mods::InventoryRow;
use cloud_terrastodon_mods::Snapshot;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;

pub(crate) struct ModDetails<'a>(pub &'a Snapshot);

impl ModDetails<'_> {
    pub fn page(&self, ui: &mut Ui, key: &str) {
        let (Ok(row), Ok((build, descriptor))) = (self.0.row(key), self.0.catalogue.resolve(key))
        else {
            ui.label("This build is no longer in the catalogue.");
            return;
        };
        ScrollArea::vertical().id_salt(key).show(ui, |ui| {
            ui.heading(format!("{}   ·   {}", row.id, row.version));
            ui.label(format!(
                "{}   /   CTMP {}",
                row.provider, build.manifest.protocol
            ));
            ui.label(&row.origin);
            ui.label(format!("Added on   {}", format_timestamp(row.added_on)));
            ui.monospace(&build.digest);
            if let Some(issue) = &row.issue {
                ui.colored_label(ui.visuals().warn_fg_color, issue);
            }
            ui.horizontal_wrapped(|ui| {
                for (name, state) in [
                    ("Present", row.present),
                    ("Permitted", row.permitted),
                    ("Selected", row.selected),
                    ("Active", row.active),
                ] {
                    ui.label(format!("{name}   {}", if state { "Yes" } else { "No" }));
                }
            });
            ui.separator();
            let mut commands = Vec::new();
            collect_commands(&descriptor.commands, "", &mut commands);
            let operations = commands
                .iter()
                .filter(|(_, c)| {
                    c.contract
                        .as_ref()
                        .is_some_and(|op| op.output != Output::Unavailable)
                })
                .count();
            let search_id = ui.id().with("mod-details-search");
            let mut search = ui
                .data(|data| data.get_temp::<String>(search_id))
                .unwrap_or_default();
            if ui
                .add(
                    eframe::egui::TextEdit::singleline(&mut search)
                        .hint_text("Find a command, operation or type")
                        .desired_width(320.),
                )
                .changed()
            {
                ui.data_mut(|data| data.insert_temp(search_id, search.clone()));
            }
            let query = search.trim().to_lowercase();
            ui.collapsing(format!("Operations ({operations})"), |ui| {
                for (path, command) in &commands {
                    let Some(op) = &command.contract else {
                        continue;
                    };
                    if op.output == Output::Unavailable || !path.to_lowercase().contains(&query) {
                        continue;
                    }
                    ui.strong(path);
                    let output = match &op.output {
                        Output::Unit => "No output",
                        Output::Value(name) | Output::Stream(name) => name,
                        Output::Unavailable => continue,
                    };
                    ui.monospace(format!(
                        "{} → {}   ·   {}",
                        op.input,
                        output,
                        op.effects
                            .iter()
                            .map(|effect| {
                                use cloud_terrastodon_registry::Effect;
                                match effect {
                                    Effect::Read => "Read",
                                    Effect::Write => "Write",
                                    Effect::Solicit => "Ask for input",
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                    if let Some(mode) = &command.transport {
                        ui.weak(mode);
                    }
                }
            });
            ui.collapsing(format!("Things ({})", descriptor.things.len()), |ui| {
                for (id, thing) in &descriptor.things {
                    if id.to_lowercase().contains(&query) {
                        ui.collapsing(id, |ui| {
                            ui.add(
                                Label::new(
                                    RichText::new(
                                        facet_json::to_string_pretty(thing).unwrap_or_else(
                                            |error| {
                                                format!("Cannot display registration · {error}")
                                            },
                                        ),
                                    )
                                    .monospace(),
                                )
                                .wrap()
                                .selectable(true),
                            );
                        });
                    }
                }
            });
            eframe::egui::CollapsingHeader::new(format!("CLI commands ({})", commands.len()))
                .default_open(true)
                .show(ui, |ui| {
                    for (path, command) in commands {
                        if !path.to_lowercase().contains(&query)
                            && !command
                                .aliases
                                .iter()
                                .any(|alias| alias.to_lowercase().contains(&query))
                        {
                            continue;
                        }
                        ui.collapsing(&path, |ui| {
                            if !command.aliases.is_empty() {
                                ui.label(format!("Aliases   {}", command.aliases.join(", ")));
                            }
                            for description in command.description.iter().chain(&command.details) {
                                ui.label(description);
                            }
                            if command
                                .contract
                                .as_ref()
                                .is_some_and(|op| op.output == Output::Unavailable)
                            {
                                ui.weak("Output metadata unavailable");
                            }
                            for arg in &command.arguments {
                                let label = if arg.flags.is_empty() {
                                    format!("<{}>", arg.name)
                                } else {
                                    arg.flags.join(", ")
                                };
                                ui.monospace(format!(
                                    "{label}   ·   {}{}",
                                    arg.value_type,
                                    if arg.required && !arg.has_default {
                                        "   required"
                                    } else {
                                        ""
                                    }
                                ));
                                if let Some(default) = &arg.shell_default {
                                    ui.weak(format!("Shell default   {default}"));
                                }
                                if arg.sensitive {
                                    ui.weak("Configure in the provider");
                                }
                                if let Some(description) = &arg.description {
                                    ui.label(description);
                                }
                                if !arg.accepted_values.is_empty() {
                                    ui.weak(arg.accepted_values.join(", "));
                                }
                            }
                        });
                    }
                });
            ui.collapsing(
                format!("Runtime files ({})", build.manifest.dependencies.len()),
                |ui| {
                    for (file, hash) in &build.manifest.dependencies {
                        ui.monospace(format!("{file}   {hash}"));
                    }
                },
            );
            ui.collapsing("Full registration", |ui| {
                ScrollArea::horizontal().show(ui, |ui| registration(ui, descriptor));
            });
        });
    }
}

fn collect_commands<'a>(
    commands: &'a [Command],
    prefix: &str,
    out: &mut Vec<(String, &'a Command)>,
) {
    for command in commands {
        let path = format!("{prefix}{}", command.name);
        out.push((path.clone(), command));
        collect_commands(&command.children, &format!("{path} "), out);
    }
}

fn registration(ui: &mut Ui, descriptor: &cloud_terrastodon_ctmp::ModDescriptor) {
    ui.add(
        Label::new(
            RichText::new(
                facet_json::to_string_pretty(descriptor)
                    .unwrap_or_else(|error| format!("Cannot display registration · {error}")),
            )
            .monospace(),
        )
        .extend()
        .selectable(true),
    );
}

impl<'row> ReflectedTableRowDetails<'row, PortalTabOpen> for ModDetails<'_> {
    fn height(&self, _: ReflectedValue<'row>) -> f32 {
        184.0
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        value: ReflectedValue<'row>,
        height: f32,
    ) -> Option<PortalTabOpen> {
        let row = value.get::<InventoryRow>()?;
        let Ok((build, descriptor)) = self.0.catalogue.resolve(&row.key) else {
            ui.label("This build is no longer in the catalogue.");
            return None;
        };
        ui.style_mut().wrap_mode = Some(eframe::egui::TextWrapMode::Extend);
        ScrollArea::both().max_height(height - 12.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.strong(format!("{} · {}", row.id, row.version));
                ui.weak(&row.provider);
            });
            if let Some(issue) = &row.issue {
                ui.colored_label(ui.visuals().warn_fg_color, issue);
            }
            ui.label(&row.origin);
            ui.label(format!("Added on   {}", format_timestamp(row.added_on)));
            ui.monospace(&build.digest);
            let roots = descriptor
                .commands
                .iter()
                .flat_map(|c| c.spellings())
                .collect::<Vec<_>>();
            ui.label(format!("Commands and aliases   {}", roots.join(", ")));
            let dependencies = &build.manifest.dependencies;
            ui.collapsing(format!("Dependencies ({})", dependencies.len()), |ui| {
                for (name, digest) in dependencies {
                    ui.monospace(format!("{name}   {digest}"));
                }
            });
            ui.collapsing("Full registration", |ui| {
                registration(ui, descriptor);
            });
        });
        None
    }
}
