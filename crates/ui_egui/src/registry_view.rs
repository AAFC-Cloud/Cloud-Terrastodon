mod registry_definition_tab;
use crate::background_load;
use crate::capture_gui_failure::capture_gui_failure;
use crate::icons::icon_preview;
use crate::portal_address::format_shell_command;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_excalidraw::CanvasIcon;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::FunctionTraitContract;
use cloud_terrastodon_registry::PureFunction;
use cloud_terrastodon_registry::RegisteredShape;
use cloud_terrastodon_registry::RegistryCatalogue;
use cloud_terrastodon_registry::RegistryFunctionEntry;
use cloud_terrastodon_registry::RegistryOperationEntry;
use cloud_terrastodon_registry::RegistryTypeContract;
use cloud_terrastodon_registry::RegistryTypeDefinition;
use cloud_terrastodon_registry::RegistryTypeEntry;
use cloud_terrastodon_registry::RegistryTypeMember;
use cloud_terrastodon_registry::RegistryTypeReference;
use cloud_terrastodon_shell::CallCommand;
use cloud_terrastodon_shell::RegistryTypeShowArgs;
use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::Ui;
use eyre::Result;
use facet::Facet;
use registry_definition_tab::RegistryDefinitionTab;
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
    Icons,
    Definition(RegisteredShape),
}

impl RegistryView {
    pub fn title(self) -> Cow<'static, str> {
        match self {
            Self::Types => "Types".into(),
            Self::Things => "Things".into(),
            Self::Operations => "Operations".into(),
            Self::Functions => "Functions".into(),
            Self::Icons => "Icons".into(),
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
            Self::Icons => Ok("ct registry icon list".into()),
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
            for view in [
                Self::Types,
                Self::Things,
                Self::Operations,
                Self::Functions,
                Self::Icons,
            ] {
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
                let (rows, description) = if self == Self::Types {
                    (
                        &catalogue.types,
                        "Facet types reachable from registrations.",
                    )
                } else {
                    (&catalogue.things, "Types registered as values.")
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
                let hint = "Search type names, modules and registration sites";
                let table = ReflectedTable::new(hint, &columns)
                    .without_selection()
                    .with_search_hint(hint);
                let key = ui.make_persistent_id("hide-wrappers");
                let mut hide_wrappers = ui
                    .data(|data| data.get_temp::<bool>(key))
                    .unwrap_or_default();
                let changed = ui
                    .horizontal_wrapped(|ui| {
                        let checkbox = ui.checkbox(&mut hide_wrappers, "Hide wrapper types");
                        ui.weak(description);
                        checkbox
                            .tooltip_above("Hide Vec<T>, Arc<T>, Option<T> and similar containers. Maps and Result stay visible.")
                            .changed()
                    })
                    .inner;
                if changed {
                    ui.data_mut(|data| data.insert_temp(key, hide_wrappers));
                    table.reset_inline_order(ui);
                }
                table.show_inline_rows(
                    ui,
                    (ui.available_height() - 74.0).max(80.0),
                    rows.len(),
                    |index| {
                        rows.get(index)
                            .filter(|row| !hide_wrappers || row.shape.wrapped_type().is_none())
                            .map(ReflectedValue::new)
                    },
                    None,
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
                functions(ui, &catalogue.functions)
            }
            Self::Icons => icons(ui),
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

fn icons(ui: &mut Ui) -> Option<PortalTabOpen> {
    let id = Id::new("linked-registry-icons");
    let rows = match ui.data(|data| data.get_temp::<Arc<Vec<CanvasIcon>>>(id)) {
        Some(rows) => rows,
        None => match CanvasIcon::search("") {
            Ok(rows) => {
                let rows = Arc::new(rows);
                ui.data_mut(|data| data.insert_temp(id, Arc::clone(&rows)));
                rows
            }
            Err(error) => {
                ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}"));
                return None;
            }
        },
    };
    ui.weak("Use the key with ct excalidraw icon to insert an SVG or PNG into a drawing.");
    let columns = [
        ReflectedTableColumn::new("Icon", "key")
            .with_key("preview")
            .with_width(96.0)
            .with_cell_renderer(icon_preview),
        ReflectedTableColumn::new("Name", "name").with_width(260.0),
        ReflectedTableColumn::new("Area", "category")
            .with_width(140.0)
            .groupable(),
        ReflectedTableColumn::new("Key", "key").with_width(360.0),
    ];
    ReflectedTable::new("registry-icons", &columns)
        .without_selection()
        .initially_sorted_by("name")
        .with_search_hint("Search icon names, areas and keys")
        .show_inline_rows(
            ui,
            (ui.available_height() - 74.0).max(80.0),
            rows.len(),
            |index| rows.get(index).map(ReflectedValue::new),
            None,
        )
}

fn functions(ui: &mut Ui, rows: &[RegistryFunctionEntry]) -> Option<PortalTabOpen> {
    let mut effects = ReflectedTableColumn::new("Effects", "effects").with_width(150.0);
    effects.render_cell = Some(show_effects);
    let columns = [
        ReflectedTableColumn::new("Function", "label").with_width(180.0),
        ReflectedTableColumn::new("Callable", "callable")
            .with_width(96.0)
            .with_header_hint("Available through the shell call command on this input type")
            .groupable(),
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
        ReflectedTableColumn::new("Contract", "trait_contract")
            .with_width(190.0)
            .with_cell_renderer(|ui, value| {
                if let Some(contract) = value.get::<FunctionTraitContract>() {
                    ui.label(contract.as_str());
                }
            }),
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
        rows,
    )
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
    let key = ui.make_persistent_id("definition-section");
    let mut section = ui
        .data(|d| d.get_temp::<RegistryDefinitionTab>(key))
        .unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        for (tab, label, count) in [
            (
                RegistryDefinitionTab::Members,
                "Fields and variants",
                value.members.len(),
            ),
            (
                RegistryDefinitionTab::Functions,
                "Functions",
                value.functions.len(),
            ),
            (
                RegistryDefinitionTab::Contracts,
                "Traits and contracts",
                value.contracts.len(),
            ),
            (
                RegistryDefinitionTab::References,
                "Used by",
                value.references.len(),
            ),
        ] {
            ui.selectable_value(&mut section, tab, format!("{label} ({count})"));
        }
    });
    ui.data_mut(|d| d.insert_temp(key, section));
    match section {
        RegistryDefinitionTab::Functions => {
            if value.functions.is_empty() {
                ui.weak("This type has no registered input functions.");
                return None;
            }
            ui.weak("Use | call name for callable functions. Select an input or output type to inspect its definition.");
            functions(ui, &value.functions)
        }
        RegistryDefinitionTab::Contracts => {
            if value.contracts.is_empty() {
                ui.weak("No traits or contracts are registered for this type.");
                return None;
            }
            ui.weak("These are the traits and capabilities explicitly registered for this type. Select a related type to follow the function signature.");
            let columns = [
                ReflectedTableColumn::new("Trait or contract", "name")
                    .with_width(360.0)
                    .groupable(),
                ReflectedTableColumn::new("Function", "function").with_width(180.0),
                ReflectedTableColumn::new("Related type", "related_name")
                    .with_width(220.0)
                    .with_navigation(|row| {
                        Some(definition(row.get::<RegistryTypeContract>()?.related_type?))
                    }),
                ReflectedTableColumn::new("Registration", "registration").with_width(330.0),
            ];
            table(
                ui,
                "Search registered traits and contracts",
                &columns,
                &value.contracts,
            )
        }
        RegistryDefinitionTab::References => {
            let columns = [
                ReflectedTableColumn::new("Related type", "name")
                    .with_width(300.0)
                    .with_navigation(|row| {
                        Some(definition(row.get::<RegistryTypeReference>()?.owner))
                    }),
                ReflectedTableColumn::new("Use", "usage").with_width(300.0),
                ReflectedTableColumn::new("Module", "module")
                    .with_width(340.0)
                    .groupable(),
            ];
            table(ui, "Search references", &columns, &value.references)
        }
        RegistryDefinitionTab::Members => {
            if value.members.is_empty() {
                ui.weak("This type has no reflected fields or variants.");
                return None;
            }
            ui.weak("Select a field to open its payload, or select its declared type to inspect the container.");
            members(ui, &value.members, (ui.available_height() - 74.0).max(80.0))
        }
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
    RegisteredShape::from_shape(AuthorizationDecisionRequest::SHAPE)
}

/// Inline schema inspection keeps unsaved rule source in the editor. The
/// registry link can also be dragged into another pane or a new split.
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
        ui.horizontal_wrapped(|ui| {
            ui.strong("Copy a function call");
            for method in PureFunction::methods(request_type().shape()) {
                if PureFunction::resolve_method(method.input_shape, method.label).is_err() {
                    continue;
                }
                let expression = CallCommand::on_variable("request", method.label);
                if ui
                    .small_button(&expression)
                    .tooltip_above(format!(
                        "Copy {expression} → {}",
                        method.output_shape.type_name()
                    ))
                    .clicked()
                {
                    ui.ctx().copy_text(expression);
                }
            }
        });
        ui.weak("Use `$request | is Execution` or `$request | is ResultDisclosure` to gate by boundary. Common fields (`$request.operation`, `$request.origin`, `$request.canonical_arguments.value`) work directly on both variants; narrow with `$request | match ResultDisclosure { ... }` for disclosure-only fields like `outcome_kind`.");
        let fields = RegistryTypeMember::of(request_type().shape());
        if let Some(destination) = members(ui, &fields, 270.0) {
            *open = Some(destination);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::portal_navigation_drag::PortalNavigationDrag;
    use crate::portal_tab_id::PortalTabId;
    use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
    use cloud_terrastodon_auth_types::AuthSource;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
    use eframe::egui::Context;
    use eframe::egui::DragAndDrop;
    use eframe::egui::Event;
    use eframe::egui::FullOutput;
    use eframe::egui::Modifiers;
    use eframe::egui::OutputCommand;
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
        view: impl FnMut(&mut Ui) -> Option<PortalTabOpen>,
    ) -> Option<PortalTabOpen> {
        hit_with_output(context, label, button, view).0
    }

    fn hit_with_output(
        context: &Context,
        label: &str,
        button: PointerButton,
        view: impl FnMut(&mut Ui) -> Option<PortalTabOpen>,
    ) -> (Option<PortalTabOpen>, Vec<OutputCommand>) {
        gesture(context, label, button, None, view)
    }

    fn render_frame(
        context: &Context,
        events: Vec<Event>,
        mut view: impl FnMut(&mut Ui) -> Option<PortalTabOpen>,
    ) -> (FullOutput, Option<PortalTabOpen>) {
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
    }

    fn gesture(
        context: &Context,
        label: &str,
        button: PointerButton,
        drag_to: Option<Pos2>,
        mut view: impl FnMut(&mut Ui) -> Option<PortalTabOpen>,
    ) -> (Option<PortalTabOpen>, Vec<OutputCommand>) {
        let mut frame = |events| render_frame(context, events, &mut view);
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
        let mut commands = Vec::new();
        for pressed in [true, false] {
            let (result, action) = frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
            open = action.or(open);
            commands.extend(result.platform_output.commands);
            if pressed && let Some(destination) = drag_to {
                let (_, moved) = frame(vec![Event::PointerMoved(destination)]);
                open = moved.or(open);
                break;
            }
        }
        (open, commands)
    }

    #[derive(Facet)]
    struct FilterProbe;
    cloud_terrastodon_registry::register_thing!(FilterProbe);

    #[test]
    fn icons_filter_by_the_same_key_used_for_insertion() -> Result<()> {
        let ctx = Context::default();
        let view = RegistryView::Icons;
        assert_eq!(view.command()?, "ct registry icon list");
        let catalogue = RegistryCatalogue::linked()?;
        let show = |ui: &mut Ui| ui.push_id(view, |ui| view.show_loaded(ui, catalogue)).inner;
        hit(
            &ctx,
            "Search icon names, areas and keys",
            PointerButton::Primary,
            show,
        );
        render_frame(
            &ctx,
            vec![Event::Text("AzureDevOpsOrganizationIcon".into())],
            show,
        );
        let (frame, _) = render_frame(&ctx, vec![], show);
        for label in [
            "Azure DevOps organizations",
            "organizations",
            "AzureDevOpsOrganizationIcon",
        ] {
            assert!(
                frame.shapes.iter().any(|shape| {
                    matches!(&shape.shape, Shape::Text(text) if text.galley.text() == label)
                }),
                "Missing {label}"
            );
        }
        Ok(())
    }

    #[test]
    fn hiding_wrappers_keeps_the_search_and_refreshes_counts_and_links() -> Result<()> {
        let ctx = Context::default();
        let catalogue = RegistryCatalogue::linked()?;
        for (view, total) in [
            (RegistryView::Types, catalogue.types.len()),
            (RegistryView::Things, catalogue.things.len()),
        ] {
            let show = |ui: &mut Ui| ui.push_id(view, |ui| view.show_loaded(ui, catalogue)).inner;
            let click = |label| hit(&ctx, label, PointerButton::Primary, show);
            click("Search type names, modules and registration sites");
            render_frame(&ctx, vec![Event::Text("filterprobe".into())], show);
            let wrapper = RegisteredShape::from_shape(<Vec<FilterProbe>>::SHAPE);
            let name = wrapper.shape().type_name().to_string();
            assert_eq!(click(&name), Some(definition(wrapper)));
            click("Hide wrapper types");
            let (frame, _) = render_frame(&ctx, vec![], show);
            let visible = |label: &str| {
                frame.shapes.iter().any(|shape| {
                    matches!(&shape.shape, Shape::Text(text) if text.galley.text() == label)
                })
            };
            assert!(visible(&format!("Showing 1 of {total} entries")));
            assert!(!visible(&name));
            assert_eq!(
                click("FilterProbe"),
                Some(definition(RegisteredShape::from_shape(FilterProbe::SHAPE)))
            );
            click("Hide wrapper types");
            assert_eq!(click(&name), Some(definition(wrapper)));
        }
        Ok(())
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
    fn registered_request_calls_are_copyable_and_link_to_their_output_type() -> Result<()> {
        let ctx = Context::default();
        let catalogue = RegistryCatalogue::linked()?;
        let request = catalogue.definition(request_type())?;
        let read = request
            .functions
            .iter()
            .find(|function| function.label == "read_only")
            .unwrap();
        assert!(read.callable);
        assert_eq!(read.output_type.shape(), bool::SHAPE);
        assert!(
            !request
                .members
                .iter()
                .any(|member| member.name == "read_only")
        );
        let view = |ui: &mut Ui| show_definition(ui, &request);
        let function_tab = format!("Functions ({})", request.functions.len());
        assert!(hit(&ctx, &function_tab, PointerButton::Primary, view).is_none());
        let output = hit(&ctx, "bool", PointerButton::Middle, view);
        assert_eq!(
            output,
            Some(PortalTabOpen::Background(
                RegistryView::Definition(read.output_type).target()
            ))
        );

        let inspect = |ui: &mut Ui| {
            let mut open = None;
            request_inspector(ui, &mut open);
            open
        };
        assert!(hit(&ctx, "$request shape", PointerButton::Primary, inspect).is_none());
        let (_, commands) = hit_with_output(
            &ctx,
            "$request.read_only()",
            PointerButton::Primary,
            inspect,
        );
        assert!(commands.iter().any(|action| matches!(action, OutputCommand::CopyText(text) if text == "$request.read_only()")));
        Ok(())
    }

    #[test]
    fn request_button_and_field_links_drag_their_exact_type_without_navigating() -> Result<()> {
        let request = RegistryView::Definition(request_type());
        let catalogue = RegistryCatalogue::linked()?;
        for (label, expected) in [
            ("Open Request Type in Registry View", request.target()),
            (
                "Execution.0",
                RegistryView::Definition(RegisteredShape::from_shape(
                    OperationAuthorizationDecisionRequest::SHAPE,
                ))
                .target(),
            ),
        ] {
            let ctx = Context::default();
            let tab = PortalTabId(73);
            ctx.data_mut(|data| data.insert_temp(PortalNavigationDrag::rendering_tab_id(), tab));
            let (open, _) = gesture(
                &ctx,
                label,
                PointerButton::Primary,
                Some(Pos2::new(1210., 360.)),
                |ui| {
                    if label == "Execution.0" {
                        request.show_loaded(ui, catalogue)
                    } else {
                        let mut open = None;
                        request_inspector(ui, &mut open);
                        open
                    }
                },
            );
            assert!(open.is_none(), "dragging {label} must not follow the link");
            let drag = DragAndDrop::payload::<PortalNavigationDrag>(&ctx)
                .unwrap_or_else(|| panic!("no navigation drag for {label}"));
            assert_eq!(drag.open.target(), &expected);
            assert_eq!(drag.title, expected.title());
            assert_eq!(drag.source_tab, Some(tab));
            assert_eq!(drag.reorder_list, None);
        }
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
        let open = hit(&ctx, "Execution.0", PointerButton::Primary, |ui| {
            request.show_loaded(ui, catalogue)
        });
        let exec = RegisteredShape::from_shape(OperationAuthorizationDecisionRequest::SHAPE);
        assert_eq!(open, Some(definition(exec)));
        let reverse = &catalogue.definition(exec)?.references;
        assert!(
            reverse
                .iter()
                .any(|row| row.owner == request_type() && row.usage.contains("Execution"))
        );
        Ok(())
    }
}
