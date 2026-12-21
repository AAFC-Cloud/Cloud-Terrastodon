use crate::background_load;
use crate::capture_gui_failure::capture_gui_failure;
use crate::portal_address::format_shell_command;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::RegisteredShape;
use cloud_terrastodon_registry::RegistryCatalogue;
use cloud_terrastodon_registry::RegistryFunctionEntry;
use cloud_terrastodon_registry::RegistryOperationEntry;
use cloud_terrastodon_registry::RegistryTypeDefinition;
use cloud_terrastodon_registry::RegistryTypeEntry;
use cloud_terrastodon_registry::RegistryTypeMember;
use cloud_terrastodon_registry::RegistryTypeReference;
use cloud_terrastodon_shell::RegistryTypeShowArgs;
use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::Ui;
use eyre::Result;
use facet::Facet;
use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;
use teamy_tracing::gui::DiagnosticReportView;

/// A shareable registry destination. Type identity is preserved through
/// navigation, including types with identical short display names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[repr(u8)]
pub enum RegistryView {
    Types,
    Things,
    Operations,
    Functions,
    Definition(RegisteredShape),
}

impl RegistryView {
    pub fn title(self) -> Cow<'static, str> {
        match self {
            Self::Types => "Types".into(),
            Self::Things => "Things".into(),
            Self::Operations => "Operations".into(),
            Self::Functions => "Functions".into(),
            Self::Definition(shape) => shape.shape().type_name().to_string().into(),
        }
    }

    pub fn target(self) -> PortalTabTarget {
        match self {
            Self::Types => PortalTabTarget::Page(PortalPage::Registry),
            _ => PortalTabTarget::Registry(self),
        }
    }

    pub fn command(self) -> Result<String> {
        match self {
            Self::Types => Ok("ct registry type list".into()),
            Self::Things => Ok("ct registry type list --things-only".into()),
            Self::Operations => Ok("ct registry operation list".into()),
            Self::Functions => Ok("ct registry entry list".into()),
            Self::Definition(name) => format_shell_command(
                "ct registry type show".into(),
                &RegistryTypeShowArgs { name },
            ),
        }
    }

    pub(crate) fn show(self, ui: &mut Ui) -> Option<PortalTabOpen> {
        let mut open = None;
        ui.horizontal_wrapped(|ui| {
            ui.heading("Registry");
            ui.separator();
            for view in [Self::Types, Self::Things, Self::Operations, Self::Functions] {
                let response = ui.selectable_label(self == view, view.title());
                open = PortalTabOpen::from_navigation_response(&response, || view.target())
                    .or(open.take());
            }
        });
        ui.separator();
        let catalogue =
            background_load::load(ui, Id::new("linked-registry"), 0, Duration::MAX, |_| {
                Ok(Arc::new(RegistryCatalogue::linked().map_err(|error| {
                    capture_gui_failure(error, "Loading registry")
                })))
            });
        let result = match catalogue {
            Ok(Some(index)) => match index.as_ref() {
                Ok(index) => ui.push_id(self, |ui| self.show_loaded(ui, index)).inner,
                Err(error) => {
                    DiagnosticReportView::new(error).show(ui);
                    None
                }
            },
            Ok(None) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Indexing linked types…");
                });
                None
            }
            Err(error) => {
                ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}"));
                None
            }
        };
        open.or(result)
    }

    fn show_loaded(self, ui: &mut Ui, catalogue: &RegistryCatalogue) -> Option<PortalTabOpen> {
        match self {
            Self::Types | Self::Things => {
                let rows = if self == Self::Types {
                    ui.weak("Every reachable Facet type, including fields, variants and collection elements.");
                    &catalogue.types
                } else {
                    ui.weak("Types registered as values, including automatically registered collection forms.");
                    &catalogue.things
                };
                let columns = [
                    ReflectedTableColumn::new("Type", "name")
                        .with_width(270.0)
                        .with_navigation(|row| {
                            Some(definition(row.get::<RegistryTypeEntry>()?.shape))
                        }),
                    ReflectedTableColumn::new("Kind", "kind")
                        .with_width(105.0)
                        .groupable(),
                    ReflectedTableColumn::new("References", "references").with_width(105.0),
                    ReflectedTableColumn::new("Module", "module")
                        .with_width(280.0)
                        .groupable(),
                    ReflectedTableColumn::new("Description", "description").with_width(350.0),
                    ReflectedTableColumn::new("Registration", "registration").with_width(310.0),
                    ReflectedTableColumn::new("Qualified name", "qualified_name").with_width(380.0),
                ];
                table(
                    ui,
                    "Search type names, modules and registration sites",
                    &columns,
                    rows,
                )
            }
            Self::Operations => {
                ui.weak("Operation contracts and shell commands. A command can select its output type at runtime.");
                let mut effects = ReflectedTableColumn::new("Effects", "effects").with_width(150.0);
                effects.render_cell = Some(show_effects);
                let columns = [
                    ReflectedTableColumn::new("Request", "name")
                        .with_width(300.0)
                        .with_navigation(|row| {
                            Some(definition(row.get::<RegistryOperationEntry>()?.request))
                        }),
                    ReflectedTableColumn::new("Output", "output_name")
                        .with_width(260.0)
                        .with_navigation(|row| {
                            Some(definition(row.get::<RegistryOperationEntry>()?.output?))
                        }),
                    effects,
                    ReflectedTableColumn::new("Shell command", "shell_command")
                        .with_width(130.0)
                        .groupable(),
                    ReflectedTableColumn::new("Subspaces", "subspaces").with_width(160.0),
                    ReflectedTableColumn::new("Module", "module")
                        .with_width(280.0)
                        .groupable(),
                    ReflectedTableColumn::new("Description", "description").with_width(320.0),
                    ReflectedTableColumn::new("Registration", "registration").with_width(330.0),
                ];
                table(
                    ui,
                    "Search requests, output types and modules",
                    &columns,
                    &catalogue.operations,
                )
            }
            Self::Functions => {
                ui.weak("Executable requests, constructors, projections and conversions registered in this build.");
                let mut effects = ReflectedTableColumn::new("Effects", "effects").with_width(150.0);
                effects.render_cell = Some(show_effects);
                let columns = [
                    ReflectedTableColumn::new("Function", "label").with_width(205.0),
                    ReflectedTableColumn::new("Input", "input")
                        .with_width(250.0)
                        .with_navigation(|row| {
                            Some(definition(row.get::<RegistryFunctionEntry>()?.input_type))
                        }),
                    ReflectedTableColumn::new("Output", "output")
                        .with_width(250.0)
                        .with_navigation(|row| {
                            Some(definition(row.get::<RegistryFunctionEntry>()?.output_type))
                        }),
                    ReflectedTableColumn::new("Kind", "kind")
                        .with_width(135.0)
                        .groupable(),
                    effects,
                    ReflectedTableColumn::new("Contract", "trait_contract").with_width(190.0),
                    ReflectedTableColumn::new("Receiver", "receiver_mode")
                        .with_width(130.0)
                        .groupable(),
                    ReflectedTableColumn::new("File", "registration_file").with_width(310.0),
                    ReflectedTableColumn::new("Line", "registration_line").with_width(65.0),
                ];
                table(
                    ui,
                    "Search function names, types and registrations",
                    &columns,
                    &catalogue.functions,
                )
            }
            Self::Definition(shape) => {
                let key = ui.make_persistent_id("definition");
                let value = match ui.data(|d| d.get_temp::<Arc<RegistryTypeDefinition>>(key)) {
                    Some(cached) => cached,
                    None => match catalogue.definition(shape) {
                        Ok(value) => {
                            let value = Arc::new(value);
                            ui.data_mut(|data| data.insert_temp(key, value.clone()));
                            value
                        }
                        Err(error) => {
                            ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}"));
                            return None;
                        }
                    },
                };
                show_definition(ui, &value)
            }
        }
    }
}

fn show_effects(ui: &mut Ui, value: ReflectedValue<'_>) {
    if let Some(effects) = value.get::<Vec<Effect>>() {
        if effects.is_empty() {
            ui.weak("Pure");
        } else {
            ui.label(
                effects
                    .iter()
                    .map(|effect| format!("{effect:?}"))
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
    }
}

fn definition(shape: RegisteredShape) -> PortalTabOpen {
    PortalTabOpen::Current(RegistryView::Definition(shape).target())
}

// The source metadata is immutable. The inline table caches the filtered row
// order and only reflects visible cells again when the user scrolls.
fn table<T: Facet<'static>>(
    ui: &mut Ui,
    hint: &'static str,
    columns: &[ReflectedTableColumn],
    rows: &[T],
) -> Option<PortalTabOpen> {
    ReflectedTable::new(hint, columns)
        .without_selection()
        .with_search_hint(hint)
        .show_inline_rows(
            ui,
            (ui.available_height() - 74.0).max(80.0),
            rows.len(),
            |index| rows.get(index).map(ReflectedValue::new),
            None,
        )
}

fn show_definition(ui: &mut Ui, value: &RegistryTypeDefinition) -> Option<PortalTabOpen> {
    ui.horizontal_wrapped(|ui| {
        ui.heading(&value.entry.name);
        ui.weak(format!("{:?}", value.entry.kind));
        if ui.small_button("Copy qualified name").clicked() {
            ui.ctx().copy_text(value.entry.qualified_name.clone());
        }
    });
    ui.monospace(&value.entry.qualified_name);
    if let Some(site) = &value.entry.registration {
        ui.weak(format!("Registered at {site}"));
    }
    if !value.documentation.is_empty() {
        ui.collapsing("Documentation", |ui| ui.label(&value.documentation));
    }
    for operation in &value.operations {
        let destination = ui
            .horizontal_wrapped(|ui| {
                ui.strong(if operation.shell_command {
                    "Shell command"
                } else {
                    "Operation"
                });
                show_effects(ui, ReflectedValue::new(&operation.effects));
                if !operation.subspaces.is_empty() {
                    ui.weak(operation.subspaces.join(", "));
                }
                ui.label("→");
                if let Some(output) = operation.output {
                    return PortalTabOpen::from_navigation_response(
                        &ui.link(output.shape().type_name().to_string()),
                        || RegistryView::Definition(output).target(),
                    );
                }
                ui.weak("Output determined at runtime");
                None
            })
            .inner;
        if destination.is_some() {
            return destination;
        }
    }
    if value.entry.shape == request_type() {
        request_aliases(ui);
    }
    let key = ui.make_persistent_id("references");
    let mut references = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(
            &mut references,
            false,
            format!("Fields and variants ({})", value.members.len()),
        );
        ui.selectable_value(
            &mut references,
            true,
            format!("Used by ({})", value.references.len()),
        );
    });
    ui.data_mut(|d| d.insert_temp(key, references));
    if references {
        let columns = [
            ReflectedTableColumn::new("Related type", "name")
                .with_width(300.0)
                .with_navigation(|row| Some(definition(row.get::<RegistryTypeReference>()?.owner))),
            ReflectedTableColumn::new("Use", "usage").with_width(300.0),
            ReflectedTableColumn::new("Module", "module")
                .with_width(340.0)
                .groupable(),
        ];
        table(ui, "Search references", &columns, &value.references)
    } else {
        if value.members.is_empty() {
            ui.weak("This type has no reflected fields or variants.");
            return None;
        }
        ui.weak("Select a field to open its payload, or select its declared type to inspect the container.");
        members(ui, &value.members, (ui.available_height() - 74.0).max(80.0))
    }
}

fn members(ui: &mut Ui, rows: &[RegistryTypeMember], height: f32) -> Option<PortalTabOpen> {
    let columns = [
        ReflectedTableColumn::new("Field or variant", "name")
            .with_width(235.0)
            .with_navigation(|row| Some(definition(row.get::<RegistryTypeMember>()?.definition?))),
        ReflectedTableColumn::new("Declared type", "type_name")
            .with_width(275.0)
            .with_navigation(|row| {
                Some(definition(row.get::<RegistryTypeMember>()?.declared_type?))
            }),
        ReflectedTableColumn::new("Wire name", "wire_name").with_width(160.0),
        ReflectedTableColumn::new("Description", "description").with_width(340.0),
    ];
    ReflectedTable::new("members", &columns)
        .without_selection()
        .with_search_hint("Search fields, variants and types")
        .show_inline_rows(
            ui,
            height,
            rows.len(),
            |index| rows.get(index).map(ReflectedValue::new),
            None,
        )
}

pub(crate) fn request_type() -> RegisteredShape {
    RegisteredShape::from_shape(OperationAuthorizationDecisionRequest::SHAPE)
}

fn request_aliases(ui: &mut Ui) {
    ui.label("In a rule, $request.arguments is the dynamic value inside canonical_arguments. Its fields depend on the command. Rule history links to each command’s argument types.");
    ui.weak("The rule engine also supplies read_only, account_selectors, tenant_selectors, caller.chat_id and chat_access_granted.");
}

/// Inline schema inspection keeps unsaved rule source in the editor. The
/// registry link supports middle-click, Ctrl-click and the split-pane menu.
pub(crate) fn request_inspector(ui: &mut Ui, open: &mut Option<PortalTabOpen>) {
    let key = ui.make_persistent_id("inspect-request");
    let mut expanded = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.toggle_value(&mut expanded, "$request shape");
        ui.data_mut(|d| d.insert_temp(key, expanded));
        let button = ui.add(Button::new("Open Request Type in Registry View"));
        if let Some(action) = PortalTabOpen::from_navigation_response(&button, || {
            RegistryView::Definition(request_type()).target()
        }) {
            *open = Some(action);
        }
    });
    if expanded {
        request_aliases(ui);
        let fields = RegistryTypeMember::of(request_type().shape());
        if let Some(destination) = members(ui, &fields, 270.0) {
            *open = Some(destination);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
    use cloud_terrastodon_auth_types::AuthSource;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::FullOutput;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;

    pub(crate) fn hit(
        context: &Context,
        label: &str,
        button: PointerButton,
        mut view: impl FnMut(&mut Ui) -> Option<PortalTabOpen>,
    ) -> Option<PortalTabOpen> {
        let mut frame = |events| {
            let mut open = None;
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1250.0, 740.0))),
                    events,
                    ..Default::default()
                },
                |ui| open = view(ui),
            );
            output.textures_delta.clear();
            (output, open)
        };
        frame(vec![]);
        let (FullOutput { shapes, .. }, _) = frame(vec![]);
        let pos = shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {label}"));
        let mut open = None;
        for pressed in [true, false] {
            open = frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ])
            .1
            .or(open);
        }
        open
    }

    #[test]
    fn devops_auth_source_opens_enum_variants_and_links_back_to_its_uses() -> Result<()> {
        let ctx = Context::default();
        let catalogue = RegistryCatalogue::linked()?;
        let arguments = RegisteredShape::from_shape(AzureDevOpsAuthenticationArgs::SHAPE);
        let source = RegisteredShape::from_shape(AuthSource::SHAPE);
        let display = |shape| {
            move |ui: &mut Ui| {
                let view = RegistryView::Definition(shape);
                ui.push_id(view, |ui| view.show_loaded(ui, catalogue)).inner
            }
        };
        let open = hit(
            &ctx,
            "auth_source",
            PointerButton::Primary,
            display(arguments),
        );
        assert_eq!(open, Some(definition(source)));
        // AuthSource serializes through a string proxy. The explorer still
        // needs to show the actual Rust variants used in typed rules.
        assert!(
            hit(
                &ctx,
                "PersonalAccessToken",
                PointerButton::Primary,
                display(source)
            )
            .is_none()
        );
        let tab = format!(
            "Used by ({})",
            catalogue.definition(source)?.references.len()
        );
        assert!(hit(&ctx, &tab, PointerButton::Primary, display(source)).is_none());
        let back = hit(
            &ctx,
            "AzureDevOpsAuthenticationArgs",
            PointerButton::Primary,
            display(source),
        );
        assert_eq!(back, Some(definition(arguments)));
        Ok(())
    }

    #[test]
    fn request_preview_opens_a_background_type_and_follows_a_field() -> Result<()> {
        let ctx = Context::default();
        let inspect = |ui: &mut Ui| {
            let mut open = None;
            request_inspector(ui, &mut open);
            open
        };
        let request = RegistryView::Definition(request_type());
        let command = request.command()?;
        assert!(command.starts_with("ct registry type show "), "{command}");
        assert!(
            command.contains(&request_type().qualified_name()),
            "{command}"
        );
        let open = hit(
            &ctx,
            "Open Request Type in Registry View",
            PointerButton::Middle,
            inspect,
        );
        assert_eq!(open, Some(PortalTabOpen::Background(request.target())));
        assert!(hit(&ctx, "$request shape", PointerButton::Primary, inspect).is_none());
        let catalogue = RegistryCatalogue::linked()?;
        let open = hit(&ctx, "origin", PointerButton::Primary, |ui| {
            request.show_loaded(ui, catalogue)
        });
        let origin = RegisteredShape::from_shape(ExecutionOrigin::SHAPE);
        assert_eq!(open, Some(definition(origin)));
        let reverse = &catalogue.definition(origin)?.references;
        assert!(
            reverse
                .iter()
                .any(|row| row.owner == request_type() && row.usage == "origin")
        );
        Ok(())
    }
}
