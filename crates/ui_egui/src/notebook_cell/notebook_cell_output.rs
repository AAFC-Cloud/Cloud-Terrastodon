use super::NotebookOutputAction;
use super::notebook_cell_error::show_cell_error;
use super::notebook_cell_preview::show_cell_preview;
use super::notebook_mapped_table::NotebookMappedTable;
use super::notebook_result_tables::NotebookResultTables;
use super::rendered_cell_text::RenderedCellText;
use crate::azure_account_picker::ACCOUNT_CONTROL_HEIGHT;
use crate::azure_account_picker::AzureAccountPicker;
use crate::azure_account_registration_form::source_label;
use crate::entra_directory_ui::entra_group_columns;
use crate::entra_directory_ui::entra_group_header;
use crate::entra_directory_ui::show_entra_group_overview;
use crate::portal_navigation_drag::PortalNavigationDrag;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_output_table::ReflectedOutputTable;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use crate::reflected_value_tree::ReflectedValueTree;
use crate::resource_output::format_label;
use crate::response_tooltip::ResponseTooltip;
use crate::stream_arrival::StreamArrival;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_app::OutputPresentation;
use cloud_terrastodon_app::output::CommandError;
use cloud_terrastodon_auth_cli::NotebookAccountSignIn;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure::EntraGroup;
use cloud_terrastodon_shell::ShellEntraGroupSelection;
use cloud_terrastodon_shell::ShellEntraGroupSummary;
use cloud_terrastodon_shell::ShellMappedEntry;
use cloud_terrastodon_shell::ShellPipelineShape;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::Layout;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eframe::egui::vec2;
use eyre::Result;
use facet::Def;
use facet::Facet;
use facet_reflect::Peek;
use facet_reflect::PeekListLike;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;
use teamy_tracing::DiagnosticReport;

/// A cell's structured output and an explicitly requested text representation.
pub(crate) struct NotebookCellOutput {
    pub value: CliOutput,
    pub(super) result_items: bool,
    pub(super) planned_shape: Option<ShellPipelineShape>,
    pub(super) stream_shape: Option<ShellPipelineShape>,
    pub(super) arrivals: Vec<StreamArrival>,
    rendered: Option<(OutputFormat, Arc<RenderedCellText>)>,
}

impl NotebookCellOutput {
    const DEFAULT_PREVIEW_HEIGHT: f32 = 400.0;

    pub(crate) fn preview(value: CliOutput, result_items: bool) -> Self {
        Self {
            value,
            result_items,
            planned_shape: None,
            stream_shape: None,
            arrivals: Vec::new(),
            rendered: None,
        }
    }

    pub fn new(output: CliOutput, scope: &CancellationScope) -> Result<Self> {
        let value = output.clone_value();
        output.into_result()?;
        let rendered = match value.presentation() {
            Some(OutputPresentation::Terminal(format)) if format != OutputFormat::Auto => {
                Self::render_text(&value, format, scope)?.map(|text| (format, Arc::new(text)))
            }
            _ => None,
        };
        Ok(Self {
            value,
            planned_shape: None,
            stream_shape: None,
            arrivals: Vec::new(),
            rendered,
            result_items: false,
        })
    }

    pub(super) fn attach_stream(&mut self, handle: &cloud_terrastodon_shell::PublishedStream) {
        self.stream_shape = handle.shape();
        if let Some(value) = self.value.peek_facet()
            && let Ok(rows) = value.innermost_peek().into_list_like()
        {
            self.arrivals = cloud_terrastodon_shell::stream_arrival_times(handle, rows.len())
                .into_iter()
                .enumerate()
                .map(|(index, received_at)| StreamArrival {
                    ordinal: index + 1,
                    received_at,
                })
                .collect();
        }
    }

    pub fn is_visible(&self) -> bool {
        self.value.has_value()
    }

    fn result_shape(&self) -> Option<ShellPipelineShape> {
        self.planned_shape
            .clone()
            .or_else(|| self.stream_shape.clone())
            .or_else(|| ShellPipelineShape::from_output(&self.value))
    }

    pub(super) fn show_shape(
        &self,
        ui: &mut Ui,
        resize_id: Id,
        demo_mode: bool,
        scope: &CancellationScope,
    ) {
        let Some(shape) = self.result_shape() else {
            ui.weak("No type information available for this result.");
            return;
        };
        match shape.describe(2, scope) {
            Ok(types) => {
                Self::preview(CliOutput::facet(types), false).show(
                    ui,
                    resize_id,
                    demo_mode,
                    scope,
                    |_, _| {},
                );
            }
            Err(error) => {
                ui.weak(format!("Could not describe result shape. {error}"));
            }
        }
    }

    pub fn show(
        &self,
        ui: &mut Ui,
        resize_id: Id,
        demo_mode: bool,
        scope: &CancellationScope,
        show_account: impl FnOnce(&mut Ui, AzureBearerAuthenticationSelection),
    ) -> Option<NotebookOutputAction> {
        self.show_with_diagnostic(ui, resize_id, demo_mode, scope, None, show_account)
    }

    pub fn show_with_diagnostic(
        &self,
        ui: &mut Ui,
        resize_id: Id,
        demo_mode: bool,
        scope: &CancellationScope,
        diagnostic: Option<(&str, &DiagnosticReport)>,
        show_account: impl FnOnce(&mut Ui, AzureBearerAuthenticationSelection),
    ) -> Option<NotebookOutputAction> {
        let presentation = self.choose_presentation(ui, resize_id.with("presentation"));
        if let Some((source, report)) = diagnostic
            && presentation == OutputPresentation::Terminal(OutputFormat::Text)
        {
            show_cell_error(ui, resize_id, source, report);
            return None;
        }
        show_cell_preview(
            ui,
            resize_id,
            "grip",
            Self::DEFAULT_PREVIEW_HEIGHT,
            "Drag to resize result preview",
            |ui, height| {
                self.show_content(ui, height, presentation, demo_mode, scope, show_account)
            },
        )
    }

    /// A fixed-height presentation inside an expandable row or a pipeline trace.
    pub(crate) fn show_embedded(
        &self,
        ui: &mut Ui,
        presentation_id: Id,
        height: f32,
        demo_mode: bool,
        scope: &CancellationScope,
        show_account: impl FnOnce(&mut Ui, AzureBearerAuthenticationSelection),
    ) -> Option<NotebookOutputAction> {
        let top = ui.next_widget_position().y;
        let format = self.choose_presentation(ui, presentation_id);
        let remaining = (height - (ui.next_widget_position().y - top)).max(60.0);
        self.show_content(ui, remaining, format, demo_mode, scope, show_account)
    }

    fn show_content(
        &self,
        ui: &mut Ui,
        height: f32,
        presentation: OutputPresentation,
        demo_mode: bool,
        scope: &CancellationScope,
        show_account: impl FnOnce(&mut Ui, AzureBearerAuthenticationSelection),
    ) -> Option<NotebookOutputAction> {
        match presentation {
            OutputPresentation::Terminal(format) => {
                self.show_text(ui, height, format, scope);
                None
            }
            OutputPresentation::Tree => {
                if let Some(value) = self.value.peek_facet() {
                    let payload = Self::result_payload(ui, value);
                    return Self::show_tree(ui, height, payload, demo_mode);
                }
                None
            }
            OutputPresentation::Rich => self.show_rich(ui, height, demo_mode, show_account),
        }
    }

    fn choose_presentation(&self, ui: &mut Ui, id: Id) -> OutputPresentation {
        let structured = self.value.peek_facet().is_some();
        let preferred = match self.value.presentation() {
            Some(OutputPresentation::Terminal(format)) if format != OutputFormat::Auto => {
                OutputPresentation::Terminal(format)
            }
            Some(choice @ (OutputPresentation::Rich | OutputPresentation::Tree)) if structured => {
                choice
            }
            _ if structured => OutputPresentation::Rich,
            _ => OutputPresentation::Terminal(OutputFormat::Text),
        };
        let mut selection = ui.data(|data| data.get_temp::<OutputPresentation>(id));
        if !structured
            && matches!(
                selection,
                Some(OutputPresentation::Rich | OutputPresentation::Tree)
            )
        {
            selection = None;
        }
        let previous = selection;
        let label = |presentation| match presentation {
            OutputPresentation::Rich => "Rich",
            OutputPresentation::Tree => "Tree",
            OutputPresentation::Terminal(format) => format_label(format),
        };
        ui.horizontal_wrapped(|ui| {
            for choice in [
                OutputPresentation::Rich,
                OutputPresentation::Tree,
                OutputPresentation::Terminal(OutputFormat::Json),
                OutputPresentation::Terminal(OutputFormat::FacetPretty),
                OutputPresentation::Terminal(OutputFormat::Text),
            ] {
                if !structured
                    && matches!(choice, OutputPresentation::Rich | OutputPresentation::Tree)
                {
                    continue;
                }
                if ui
                    .selectable_label(selection.unwrap_or(preferred) == choice, label(choice))
                    .clicked()
                {
                    selection = (choice != preferred).then_some(choice);
                }
            }
            if selection.is_some()
                && ui
                    .small_button("↺")
                    .tooltip_above("Use command format")
                    .clicked()
            {
                selection = None;
            }
        });
        if selection != previous {
            ui.data_mut(|data| match selection {
                Some(choice) => {
                    data.insert_temp(id, choice);
                }
                None => data.remove::<OutputPresentation>(id),
            });
        }
        selection.unwrap_or(preferred)
    }

    fn render_text(
        value: &CliOutput,
        format: OutputFormat,
        scope: &CancellationScope,
    ) -> Result<Option<RenderedCellText>> {
        let mut rendered = value
            .render_styled_preview(format, scope)?
            .map(RenderedCellText::new);
        if format == OutputFormat::FacetPretty
            && let Some(text) = rendered.as_mut()
            && let Some(entries) = value
                .peek_facet()
                .and_then(|peek| peek.get::<Vec<ShellMappedEntry>>().ok())
        {
            let mut schemas = std::collections::BTreeSet::new();
            for entry in entries {
                scope.bail_if_cancelled()?;
                let fields = ["key", "value"]
                    .into_iter()
                    .filter_map(|name| {
                        let ty = NotebookMappedTable::entry_field(entry, name)?.display()?;
                        Some(format!("{name}: {ty}"))
                    })
                    .collect::<Vec<_>>();
                if !fields.is_empty() {
                    schemas.insert(format!("ShellMappedEntry {{ {} }}", fields.join(", ")));
                }
            }
            if !schemas.is_empty() {
                text.schema = Some(schemas.into_iter().collect::<Vec<_>>().join("\n"));
            }
        }
        Ok(rendered)
    }

    fn show_text(&self, ui: &mut Ui, height: f32, format: OutputFormat, scope: &CancellationScope) {
        if let Some((_, rendered)) = self
            .rendered
            .as_ref()
            .filter(|(rendered, _)| *rendered == format)
        {
            Self::show_rendered_text(ui, height, format, rendered);
            return;
        }
        let row_count = self
            .value
            .peek_facet()
            .and_then(|value| value.into_list_like().ok())
            .map(|rows| rows.len());
        let id = ui.make_persistent_id(("rendered-result", format));
        let cached = ui
            .data(|data| {
                data.get_temp::<(Option<usize>, Arc<Result<Option<RenderedCellText>, String>>)>(id)
            })
            .filter(|(count, _)| *count == row_count)
            .map(|(_, rendered)| rendered);
        let preview = cached.unwrap_or_else(|| {
            let preview = Arc::new(
                Self::render_text(&self.value, format, scope).map_err(|error| format!("{error:#}")),
            );
            if !scope.is_cancelled() {
                ui.data_mut(|data| data.insert_temp(id, (row_count, Arc::clone(&preview))));
            }
            preview
        });
        match preview.as_ref() {
            Ok(Some(rendered)) => Self::show_rendered_text(ui, height, format, rendered),
            Ok(None) => (),
            Err(error) => {
                ui.weak(error);
            }
        }
    }

    fn show_rendered_text(
        ui: &mut Ui,
        height: f32,
        format: OutputFormat,
        rendered: &RenderedCellText,
    ) {
        let label = format_label(format);
        let top = ui.next_widget_position().y;
        if ui
            .add(Button::new(format!("Copy {label}")).frame_when_inactive(false))
            .clicked()
        {
            ui.ctx().copy_text(rendered.as_str().to_owned());
        }
        if let Some(schema) = &rendered.schema {
            ui.weak(schema);
        }
        let remaining = (height - (ui.next_widget_position().y - top)).max(40.0);
        rendered.show(ui, Self::preview_scroll_area(label, remaining));
    }

    fn show_tree(
        ui: &mut Ui,
        height: f32,
        value: Peek<'_, 'static>,
        demo_mode: bool,
    ) -> Option<NotebookOutputAction> {
        ReflectedValueTree::show_preview(
            ui,
            value,
            Self::preview_scroll_area("reflected-result", height),
            demo_mode,
        )
        .map(NotebookOutputAction::Open)
    }

    fn result_payload<'a>(ui: &mut Ui, value: Peek<'a, 'static>) -> Peek<'a, 'static> {
        if let Ok(result) = value.into_result() {
            if let Some(ok) = result.ok() {
                ui.weak("Ok");
                return ok
                    .into_pointer()
                    .ok()
                    .and_then(|ptr| ptr.borrow_inner())
                    .unwrap_or(ok);
            }
            if let Some(err) = result.err() {
                ui.colored_label(ui.visuals().error_fg_color, "Err");
                return err;
            }
        }
        value
    }

    fn show_rich(
        &self,
        ui: &mut Ui,
        height: f32,
        demo_mode: bool,
        show_account: impl FnOnce(&mut Ui, AzureBearerAuthenticationSelection),
    ) -> Option<NotebookOutputAction> {
        if let Some(value) = self.value.peek_facet() {
            let value = Self::result_payload(ui, value);
            let inner = value.innermost_peek();
            if let Ok(error) = inner.get::<CommandError>() {
                Self::preview_scroll_area("command-error", height).show(ui, |ui| {
                    ui.colored_label(ui.visuals().error_fg_color, &error.message);
                    for cause in &error.causes {
                        ui.monospace(cause);
                    }
                    if !error.spans.is_empty()
                        && let Some(table) = ReflectedOutputTable::new(Peek::new(&error.spans))
                    {
                        ui.strong("Span trace");
                        let id = ui.make_persistent_id("command-error-spans");
                        table.show(ui, id, height);
                    }
                });
                return None;
            }
            if let Ok(sign_in) = inner.get::<NotebookAccountSignIn>() {
                return Self::show_account_sign_in(ui, sign_in, show_account);
            }
            if let Ok(selection) = inner.get::<ShellEntraGroupSelection>() {
                return Self::show_group_selection(ui, height, selection, demo_mode, show_account);
            }
            if let Ok(selection) = inner.get::<ShellEntraGroupSelection<ShellEntraGroupSummary>>() {
                return Self::show_group_selection(ui, height, selection, true, show_account);
            }
            if let Ok(group) = inner.get::<EntraGroup>() {
                let title = PortalTabTarget::EntraGroup(group.id);
                let title = if demo_mode {
                    title.title()
                } else {
                    group.display_name.as_str().into()
                };
                let navigation = Self::preview_scroll_area("group-result", height)
                    .show(ui, |ui| {
                        let navigation = entra_group_header(ui, &title);
                        show_entra_group_overview(
                            ui,
                            group.id,
                            group.visibility.as_deref(),
                            group.security_enabled,
                            group.mail.as_deref().filter(|_| !demo_mode),
                            group.description.as_deref().filter(|_| !demo_mode),
                        );
                        navigation
                    })
                    .inner;
                return navigation.map(NotebookOutputAction::Open);
            }
            if let Ok(group) = inner.get::<ShellEntraGroupSummary>() {
                let navigation = Self::preview_scroll_area("group-result", height)
                    .show(ui, |ui| {
                        let navigation =
                            entra_group_header(ui, &PortalTabTarget::EntraGroup(group.id).title());
                        show_entra_group_overview(
                            ui,
                            group.id,
                            group.visibility.as_deref(),
                            group.security_enabled,
                            None,
                            None,
                        );
                        navigation
                    })
                    .inner;
                return navigation.map(NotebookOutputAction::Open);
            }
            if let Some(shape @ ShellPipelineShape::Projection { .. }) =
                ShellPipelineShape::from_output(&self.value)
                && let Some(table) = ReflectedOutputTable::new_with_shape(value, Some(&shape))
            {
                let id = ui.make_persistent_id("result-table");
                return table.show(ui, id, height).map(NotebookOutputAction::Open);
            }
            if let Ok(rows) = inner.into_list_like() {
                if (self.result_items || matches!(rows.def().t().def, Def::Result(_)))
                    && let Some(results) = NotebookResultTables::split(rows, demo_mode)
                {
                    return results
                        .show(ui, height, &self.arrivals)
                        .map(NotebookOutputAction::Open);
                }
                if rows.def().t().is_type::<ShellMappedEntry>()
                    || self
                        .stream_shape
                        .as_ref()
                        .is_some_and(ShellPipelineShape::is_mapped_entries)
                {
                    return NotebookMappedTable { demo_mode }
                        .show(ui, height, rows, &self.arrivals)
                        .map(NotebookOutputAction::Open);
                }
                let mut row = rows.def().t();
                while let Def::Pointer(pointer) = row.def
                    && let Some(pointee) = pointer.pointee
                {
                    row = pointee;
                }
                if row.is_type::<EntraGroup>() || row.is_type::<ShellEntraGroupSummary>() {
                    return Self::show_group_rows(
                        ui,
                        height,
                        rows,
                        demo_mode || row.is_type::<ShellEntraGroupSummary>(),
                        None,
                        &self.arrivals,
                    );
                }
                if let Some(mut columns) = rows
                    .get(0)
                    .map(ReflectedValue::from_peek)
                    .and_then(|row| NotebookMappedTable::directory_columns(row, demo_mode))
                {
                    StreamArrival::prepend_columns(&mut columns, &self.arrivals);
                    let id = ui.make_persistent_id("shell-directory-objects");
                    return ReflectedTable::new(id, &columns)
                        .with_search_hint("Search directory objects")
                        .without_selection()
                        .with_object_inspector()
                        .show_inline_rows(
                            ui,
                            height,
                            rows.len(),
                            |index| {
                                rows.get(index)
                                    .map(ReflectedValue::from_peek)
                                    .map(ReflectedValueCloudExt::directory_payload)
                                    .map(|row| row.with_arrival(self.arrivals.get(index)))
                            },
                            None,
                        )
                        .map(NotebookOutputAction::Open);
                }
                if !self.arrivals.is_empty() || self.stream_shape.is_some() {
                    let mut columns = ReflectedOutputTable::columns(row);
                    if columns.is_empty()
                        && let Some(shape) = self.stream_shape.as_ref()
                    {
                        columns = ReflectedOutputTable::columns_for_pipeline_shape(shape);
                    }
                    if columns.is_empty() {
                        columns = ReflectedOutputTable::columns_for_dynamic_rows(rows.iter());
                    }
                    if columns.is_empty() {
                        columns.push(ReflectedTableColumn::new("Value", ""));
                    }
                    StreamArrival::prepend_columns(&mut columns, &self.arrivals);
                    return ReflectedTable::new(ui.make_persistent_id("stream-results"), &columns)
                        .without_selection()
                        .with_object_inspector()
                        .show_inline_rows(
                            ui,
                            height,
                            rows.len(),
                            |index| {
                                rows.get(index).map(|row| {
                                    ReflectedValue::from_peek(row)
                                        .with_arrival(self.arrivals.get(index))
                                })
                            },
                            None,
                        )
                        .map(NotebookOutputAction::Open);
                }
            }
            if let Some(table) =
                ReflectedOutputTable::new_with_shape(value, self.stream_shape.as_ref())
            {
                let id = ui.make_persistent_id("result-table");
                return table.show(ui, id, height).map(NotebookOutputAction::Open);
            }
            return Self::show_tree(ui, height, value, demo_mode);
        }
        None
    }

    fn preview_scroll_area(id: &'static str, height: f32) -> ScrollArea {
        // Reserve a viewport even when the cell begins below the notebook's visible area.
        ScrollArea::both()
            .id_salt(id)
            .max_height(height)
            .min_scrolled_height(height)
    }

    fn show_account_sign_in(
        ui: &mut Ui,
        sign_in: &NotebookAccountSignIn,
        show_account: impl FnOnce(&mut Ui, AzureBearerAuthenticationSelection),
    ) -> Option<NotebookOutputAction> {
        let authentication = sign_in.authentication();
        let title = if sign_in.reauthenticate {
            "Reauthenticate Azure account"
        } else {
            "Azure account sign-in"
        };
        let source = source_label(AzureAccountPicker::selected_source(authentication));
        let mut details = vec![source];
        if sign_in.uses_device_code() {
            details.push("Device code");
        }
        if sign_in.reauthenticate {
            details.push("Replaces the current session");
        }
        let detail_text = details.join(" · ");
        let status_id = ui.make_persistent_id("account-sign-in-status");
        let mut action = None;

        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), ACCOUNT_CONTROL_HEIGHT),
                Layout::right_to_left(Align::Center),
                |ui| {
                    show_account(ui, authentication);
                    ui.add_space(12.0);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.strong(title);
                    });
                },
            );
            if sign_in.interactive_sign_in().is_some() {
                ui.weak(detail_text);
            } else {
                ui.weak(format!(
                    "{detail_text} · Manage workload identity credentials on the Accounts page."
                ));
            }
            ui.horizontal_wrapped(|ui| {
                let open_button = ui.button("Open account page").tooltip_above(
                    "Open this account on the Accounts page. Middle-click or Ctrl+click opens a background tab.",
                );
                PortalNavigationDrag::page(&open_button, PortalPage::Accounts, |drag| {
                    let reauthenticate = sign_in.reauthenticate;
                    drag.after_open(move |app, _| {
                        app.show_account_sign_in_details(authentication, reauthenticate);
                    });
                });
                if PortalTabOpen::opens_in_background(&open_button) {
                    ui.data_mut(|data| data.remove::<String>(status_id));
                    action = Some(NotebookOutputAction::OpenAccount {
                        authentication,
                        reauthenticate: sign_in.reauthenticate,
                        background: true,
                    });
                } else if open_button.clicked() {
                    ui.data_mut(|data| data.remove::<String>(status_id));
                    action = Some(NotebookOutputAction::OpenAccount {
                        authentication,
                        reauthenticate: sign_in.reauthenticate,
                        background: false,
                    });
                }
                if let Some(interactive) = sign_in.interactive_sign_in() {
                    let label = match (sign_in.reauthenticate, sign_in.uses_device_code()) {
                        (true, true) => "Reauthenticate with device code",
                        (true, false) => "Reauthenticate",
                        (false, true) => "Sign in with device code",
                        (false, false) => "Sign in",
                    };
                    if ui.button(label).clicked() {
                        action = Some(NotebookOutputAction::StartAccountSignIn {
                            status_id,
                            sign_in: interactive,
                        });
                    }
                }
            });
            if let Some(status) = ui.data(|data| data.get_temp::<String>(status_id)) {
                ui.colored_label(ui.visuals().warn_fg_color, status);
            }
        });

        action
    }

    fn show_group_selection<T: Facet<'static>>(
        ui: &mut Ui,
        height: f32,
        selection: &ShellEntraGroupSelection<T>,
        demo_mode: bool,
        show_account: impl FnOnce(&mut Ui, AzureBearerAuthenticationSelection),
    ) -> Option<NotebookOutputAction> {
        let account = selection.account();
        let rows = Peek::new(selection.groups()).into_list_like().ok()?;
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), ACCOUNT_CONTROL_HEIGHT),
            Layout::right_to_left(Align::Center),
            |ui| show_account(ui, account),
        );
        Self::show_group_rows(ui, height, rows, demo_mode, Some(account), &[])
    }

    fn show_group_rows(
        ui: &mut Ui,
        height: f32,
        rows: PeekListLike<'_, 'static>,
        demo_mode: bool,
        account: Option<AzureBearerAuthenticationSelection>,
        arrivals: &[StreamArrival],
    ) -> Option<NotebookOutputAction> {
        let mut columns = entra_group_columns(demo_mode);
        StreamArrival::prepend_columns(&mut columns, arrivals);
        ReflectedTable::new(ui.make_persistent_id("shell-entra-groups"), &columns)
            .scope_links(&|link| link.with_directory_account(account))
            .with_search_hint("Search groups by name or ID")
            .without_selection()
            .with_object_inspector()
            .show_inline_rows(
                ui,
                height,
                rows.len(),
                |index| {
                    rows.get(index)
                        .map(|row| ReflectedValue::from_peek(row).with_arrival(arrivals.get(index)))
                },
                None,
            )
            .map(NotebookOutputAction::Open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_tab_open::PortalTabOpen;
    use crate::reflected_value::tests::selected_entra_group_fixture;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use cloud_terrastodon_shell::ShellVariables;
    use eframe::egui::Context;
    use eframe::egui::CursorIcon;
    use eframe::egui::DragAndDrop;
    use eframe::egui::Event;
    use eframe::egui::FullOutput;
    use eframe::egui::Label;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn directory_previews_in_separate_cells_have_independent_widgets() -> Result<()> {
        use cloud_terrastodon_azure::EntraDirectoryObjectUser;
        CancellationToken::new().with_scope(|scope| {
            let output = NotebookCellOutput::preview(
                CliOutput::facet(vec![EntraDirectoryObjectUser {
                    id: "00000000-0000-0000-0000-000000000001".parse()?,
                    display_name: Some("Example".into()),
                    user_principal_name: None,
                    mail: None,
                }]),
                false,
            );
            let ctx = Context::default();
            ctx.options_mut(|o| o.warn_on_id_clash = true);
            for count in [1, 2] {
                let mut frame = ctx.run_ui(RawInput::default(), |ui| {
                    for cell in 0..count {
                        ui.push_id(cell, |ui| {
                            let id = ui.make_persistent_id("height");
                            output.show(ui, id, false, &scope, |_, _| {});
                        });
                    }
                });
                frame.textures_delta.clear();
                let labels = frame
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        Shape::Text(text) => Some(text.galley.text()),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    labels
                        .iter()
                        .filter(|s| s.starts_with("Display name"))
                        .count(),
                    count
                );
                assert!(
                    !labels.iter().any(|s| s.contains("use of widget ID")),
                    "{labels:?}"
                );
            }
            Ok(())
        })
    }

    #[test]
    fn notebook_failure_switches_between_diagnostic_and_structured_views() -> Result<()> {
        use cloud_terrastodon_app::output::CommandErrorSpan;

        CancellationToken::new().with_scope(|scope| {
            let report =
                DiagnosticReport::new(eyre::eyre!("missing tenant").wrap_err("preparing stage"));
            let mut failure = CommandError::capture(&report.report, report.to_string());
            failure.spans.push(CommandErrorSpan {
                name: "shell_cell".into(),
                target: "test".into(),
                fields: "cell_id=1".into(),
                file: None,
                line: None,
            });
            let output = NotebookCellOutput::preview(failure.into_output(), false);
            let ctx = Context::default();
            let id = Id::new("failure-preview");
            for (view, label) in [
                (None, "Copy cell and error"),
                (Some(OutputPresentation::Rich), "Span trace"),
                (Some(OutputPresentation::Tree), "Err"),
                (
                    Some(OutputPresentation::Terminal(OutputFormat::Json)),
                    "Copy JSON",
                ),
                (
                    Some(OutputPresentation::Terminal(OutputFormat::FacetPretty)),
                    "Copy Facet Pretty",
                ),
                (
                    Some(OutputPresentation::Terminal(OutputFormat::Text)),
                    "Copy cell and error",
                ),
            ] {
                let mut frame = ctx.run_ui(RawInput::default(), |ui| {
                    if let Some(view) = view {
                        ui.data_mut(|data| data.insert_temp(id.with("presentation"), view));
                    }
                    output.show_with_diagnostic(
                        ui,
                        id,
                        false,
                        &scope,
                        Some(("run-as agent { az rg list }", &report)),
                        |_, _| {},
                    );
                });
                frame.textures_delta.clear();
                assert!(
                    frame.shapes.iter().any(|clipped| {
                        matches!(&clipped.shape, Shape::Text(text) if text.galley.text() == label)
                    }),
                    "missing {label} in {view:?}"
                );
            }
            Ok(())
        })
    }

    #[test]
    fn notebook_opens_nested_lists_and_changes_one_visible_level_at_a_time() -> Result<()> {
        use cloud_terrastodon_azure::EntraDirectoryObjectUser;

        CancellationToken::new().with_scope(|scope| {
            let typed: Vec<Option<Arc<Vec<EntraDirectoryObjectUser>>>> = facet_json::from_str(
                r#"[[{"id":"10000000-0000-4000-8000-000000000001","displayName":"First user","mail":"first@example.test"}],
                     [{"id":"10000000-0000-4000-8000-000000000002","displayName":"Second user","mail":"second@example.test"}]]"#,
            )?;
            let dynamic: ShellMappedEntry = facet_json::from_str(
                r#"{"key":null,"value":[[{"displayName":"First user","mail":"first@example.test"}],
                                       [{"displayName":"Second user","mail":"second@example.test"}]]}"#,
            )?;
            for output in [CliOutput::facet(typed), CliOutput::facet(dynamic.value)] {
                let cell = NotebookCellOutput::new(output, &scope)?;
                let context = Context::default();
                context.global_style_mut(|style| style.animation_time = 0.0);
                let draw = |events| {
                    let mut frame = context.run_ui(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            cell.show(ui, Id::new("result-height"), false, &scope, |_, _| {});
                        },
                    );
                    frame.textures_delta.clear();
                    frame
                };
                let position = |frame: &FullOutput, label: &str| {
                    frame.shapes.iter().find_map(|clipped| match &clipped.shape {
                        Shape::Text(text) if text.galley.text().starts_with(label) => {
                            let center = text.visual_bounding_rect().center();
                            clipped.clip_rect.contains(center).then_some(center)
                        }
                        _ => None,
                    })
                };
                let click = |label| {
                    let target = position(&draw(vec![]), label).unwrap();
                    for pressed in [true, false] {
                        draw(vec![
                            Event::PointerMoved(target),
                            Event::PointerButton {
                                pos: target,
                                button: PointerButton::Primary,
                                pressed,
                                modifiers: Modifiers::NONE,
                            },
                        ]);
                    }
                    draw(vec![])
                };
                let first = draw(vec![]);
                assert!(position(&first, "1 · First user").is_some());
                assert!(position(&first, "1 · Second user").is_some());
                assert!(position(&first, "first@example.test").is_none());

                let expanded = click("+");
                assert!(position(&expanded, "first@example.test").is_some());
                assert!(position(&expanded, "second@example.test").is_some());

                let collapsed = click("-");
                assert!(position(&collapsed, "1 · First user").is_some());
                assert!(position(&collapsed, "first@example.test").is_none());
                assert!(position(&click("-"), "1 · First user").is_none());
                assert!(position(&click("-"), "1 (1)").is_none());
                let outer = click("+");
                assert!(position(&outer, "1 (1)").is_some());
                assert!(position(&outer, "1 · First user").is_none());
                assert!(position(&click("+"), "1 · First user").is_some());

                // A manually closed sibling participates in the next level expansion.
                let closed = click("1 (1)");
                assert!(position(&closed, "1 · First user").is_none());
                assert!(position(&closed, "1 · Second user").is_some());
                let reopened = click("+");
                assert!(position(&reopened, "1 · First user").is_some());
                assert!(position(&reopened, "first@example.test").is_none());
            }
            Ok(())
        })
    }

    #[test]
    fn mapped_groups_expand_the_member_table_for_the_sorted_row() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let (account, _) = selected_entra_group_fixture()?;
            let group_id = "11111111-1111-1111-1111-111111111111";
            let member_id = "22222222-2222-2222-2222-222222222222";
            let result = vec![
                ShellMappedEntry {
                    key: facet_json::from_str(
                        r#"{"id":"second","displayName":"Zulu group","securityEnabled":true}"#,
                    )?,
                    value: facet_json::from_str(
                        r##"[{"id":"member-z","displayName":"Zulu member","@odata.type":"#microsoft.graph.user"}]"##,
                    )?,
                    key_account: None,
                    key_shape: None,
                    value_shape: None,
                },
                ShellMappedEntry {
                    key: facet_json::from_str(&format!(
                        r#"{{"id":"{group_id}","displayName":"Alpha group","securityEnabled":false}}"#,
                    ))?,
                    value: facet_json::from_str(&format!(
                        r#"[{{"id":"{member_id}","displayName":"Alpha member","userPrincipalName":"alpha@example.test"}}]"#,
                    ))?,
                    key_account: Some(account),
                    key_shape: None,
                    value_shape: None,
                },
            ];
            let cell = NotebookCellOutput::new(CliOutput::facet(result), &scope)?;
            let context = Context::default();
            let draw = |events| {
                let mut action = None;
                let mut frame = context.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 630.0))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        action = cell.show(ui, Id::new("result-height"), false, &scope, |_, _| {});
                    },
                );
                frame.textures_delta.clear();
                (frame, action)
            };
            let visible_label = |frame: &FullOutput, label| {
                frame.shapes.iter().find_map(|clipped| match &clipped.shape {
                    Shape::Text(text) if text.galley.text() == label => {
                        let center = text.visual_bounding_rect().center();
                        clipped.clip_rect.contains(center).then_some(center)
                    }
                    _ => None,
                })
            };
            let (frame, _) = draw(vec![]);
            let alpha = visible_label(&frame, "Alpha group").unwrap();
            let zulu = visible_label(&frame, "Zulu group").unwrap();
            let toggle = visible_label(&frame, "▸").unwrap();
            assert!(alpha.y < zulu.y);
            assert!((toggle.y - alpha.y).abs() < 5.0);
            assert!(visible_label(&frame, "Alpha member").is_none());
            let click = |position, button| {
                draw(vec![
                    Event::PointerMoved(position),
                    Event::PointerButton {
                        pos: position,
                        button,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    },
                ]);
                draw(vec![
                    Event::PointerMoved(position),
                    Event::PointerButton {
                        pos: position,
                        button,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    },
                ]).1
            };
            let group_target = PortalTabTarget::EntraGroup(group_id.parse()?);
            let group_id_label = visible_label(&frame, group_id).unwrap();
            for label in [alpha, group_id_label] {
                assert!(matches!(
                    click(label, PointerButton::Primary),
                    Some(NotebookOutputAction::Open(PortalTabOpen::DirectoryLink {
                        target,
                        background: false,
                        account: selected,
                    })) if target == group_target && selected == account
                ));
            }
            assert!(click(toggle, PointerButton::Primary).is_none());
            let (frame, _) = draw(vec![]);
            let member = visible_label(&frame, "Alpha member").unwrap();
            let zulu = visible_label(&frame, "Zulu group").unwrap();
            assert!(alpha.y < member.y && member.y < zulu.y);
            assert!(visible_label(&frame, "Zulu member").is_none());
            let member_target = PortalTabTarget::EntraUser(member_id.parse()?);
            let member_id_label = visible_label(&frame, member_id).unwrap();
            for label in [member, member_id_label] {
                assert!(matches!(
                    click(label, PointerButton::Middle),
                    Some(NotebookOutputAction::Open(PortalTabOpen::DirectoryLink {
                        target,
                        background: true,
                        account: selected,
                    })) if target == member_target && selected == account
                ));
            }
            draw(vec![
                Event::PointerMoved(member),
                Event::PointerButton {
                    pos: member, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE,
                }
            ]);
            let (_, action) = draw(vec![Event::PointerMoved(Pos2::new(1170., 310.))]);
            assert!(action.is_none());
            let drag = DragAndDrop::payload::<PortalNavigationDrag>(&context).unwrap();
            assert_eq!(drag.open().unwrap(), &PortalTabOpen::DirectoryLink {
                target: member_target,
                background: false,
                account,
            });
            Ok(())
        })
    }

    #[tokio::test]
    async fn mapped_group_inspector_retains_group_and_variant_payload_types() -> Result<()> {
        use crate::reflected_table_row_details::ReflectedTableRowDetails;
        use cloud_terrastodon_azure::EntraDirectoryObject;
        use cloud_terrastodon_azure::EntraDirectoryObjectUser;
        use cloud_terrastodon_ui_shell::reflected_object_format::ReflectedObjectFormat;
        use cloud_terrastodon_ui_shell::reflected_object_inspector::ReflectedObjectInspector;
        use std::collections::HashSet;
        CancellationToken::new().with_async_scope(async |scope| {
            let (account, group) = selected_entra_group_fixture()?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?, Arc::new(AnonymousAuthenticationProvider), scope,
            );
            let mut variables = ShellVariables::default();
            variables.store(CliOutput::facet(ShellEntraGroupSelection::new(account, vec![group])));
            variables.store(CliOutput::facet(vec![EntraDirectoryObject::User(EntraDirectoryObjectUser {
                id: "00000000-0000-0000-0000-000000000001".parse()?,
                display_name: None, mail: None, user_principal_name: None,
            })]));
            let output = "var show temp1 | map { $0.groups | map { var show temp2 | where-variant User } } | var set actual-members"
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare_notebook_with_variables(&executor, Some(&variables), false).await?
                .invoke_with_variables_mut(&executor, &mut variables).await?;
            let entries = output.peek_facet().unwrap().get::<Vec<ShellMappedEntry>>()?;
            let row = NotebookMappedTable { demo_mode: false }
                .inspectable_value(ReflectedValue::new(&entries[0])).unwrap();
            let ctx = Context::default();
            let pretty = NotebookCellOutput::render_text(
                &output, OutputFormat::FacetPretty, executor.cancellation(),
            )?.unwrap();
            let schema = pretty.schema.as_deref().unwrap();
            assert!(schema.contains("key: EntraGroup, value: Vec<EntraDirectoryObjectUser>"));
            assert!(!pretty.as_str().contains("key: EntraGroup"));
            let resolve = NotebookMappedTable::item_fields(entries[0].value_shape.as_ref());
            let member = ReflectedValue::from_peek(
                row.field("value").unwrap().dynamic().unwrap().array_get(0).unwrap(),
            ).with_field_shapes(&resolve);
            let mut nested = ctx.run_ui(RawInput::default(), |ui| {
                ReflectedObjectInspector::show_body(
                    ui, Id::new("nested-member"), member, ReflectedObjectFormat::Rich, 2000.0,
                );
            });
            nested.textures_delta.clear();
            let nested_labels = nested.shapes.iter().filter_map(|s| match &s.shape {
                Shape::Text(t) => Some(t.galley.text()), _ => None,
            }).collect::<Vec<_>>();
            for ty in ["EntraUserId", "Option<UserPrincipalName>"] {
                assert!(nested_labels.contains(&ty), "{nested_labels:?}");
            }
            let id = Id::new("mapped-inspector");
            ctx.data_mut(|data| data.insert_temp(ReflectedObjectInspector::expanded_paths_id(id),
                HashSet::from(["key".to_owned(), "value".to_owned(), "value[0]".to_owned()])));
            let mut frame = ctx.run_ui(RawInput::default(), |ui| {
                ReflectedObjectInspector::show_body(ui, id, row, ReflectedObjectFormat::Rich, 2000.0);
            });
            frame.textures_delta.clear();
            let labels = frame.shapes.iter().filter_map(|s| match &s.shape {
                Shape::Text(t) => Some(t.galley.text()), _ => None,
            }).collect::<Vec<_>>();
            for expected in ["EntraGroup", "EntraGroupId", "Vec<EntraDirectoryObjectUser>", "EntraUserId"] {
                assert!(labels.contains(&expected), "missing {expected}: {labels:?}");
            }
            for hidden in ["key_account", "key_shape", "value_shape"] {
                assert!(!labels.contains(&hidden));
                assert!(!row.redacted_json_pretty().contains(hidden));
            }
            Ok(())
        }).await
    }

    #[tokio::test]
    async fn group_map_retains_the_captured_account_after_transforming_values() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let (account, group) = selected_entra_group_fixture()?;
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut variables = ShellVariables::default();
                variables.store(CliOutput::facet(ShellEntraGroupSelection::new(
                    account,
                    vec![group],
                )));
                let expression = concat!(
                    "$temp1 | map { $0.groups | map { $_.id } }",
                    " | map --values { $_ }"
                );
                let output = expression
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&executor)
                    .await?
                    .invoke_with_variables_mut(&executor, &mut variables)
                    .await?;
                let entries = output
                    .peek_facet()
                    .unwrap()
                    .get::<Vec<ShellMappedEntry>>()?;
                assert_eq!(entries.len(), 1);
                assert_eq!(entries[0].key_account, Some(account));
                Ok(())
            })
            .await
    }

    #[test]
    fn notebook_result_height_survives_a_new_output_revision() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let long = NotebookCellOutput::new(
                CliOutput::facet((0..150).collect::<Vec<_>>())
                    .with_default_format(OutputFormat::Json),
                &scope,
            )?;
            let short = NotebookCellOutput::new(CliOutput::facet("Short result"), &scope)?;
            let context = Context::default();
            let resize_id = Id::new("result-height");
            let frame = |events, revision, result: &NotebookCellOutput| {
                let mut frame = context.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 640.0))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.push_id(revision, |ui| {
                                    result.show(ui, resize_id, false, &scope, |_, _| {})
                                });
                            });
                    },
                );
                frame.textures_delta.clear();
                (
                    context
                        .read_response(resize_id.with("grip"))
                        .unwrap()
                        .rect
                        .center(),
                    frame.platform_output.cursor_icon,
                )
            };
            let (grip, _) = frame(vec![], 0, &long);
            assert_eq!(
                frame(vec![Event::PointerMoved(grip)], 0, &long).1,
                CursorIcon::ResizeVertical
            );
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(vec![button(grip, true)], 0, &long);
            let dragged = grip + vec2(0.0, 50.0);
            frame(vec![Event::PointerMoved(dragged)], 0, &long);
            assert_eq!(
                context.data(|data| data.get_temp::<f32>(resize_id)),
                Some(NotebookCellOutput::DEFAULT_PREVIEW_HEIGHT + 50.0)
            );
            frame(vec![button(dragged, false)], 0, &long);
            let (resized, _) = frame(vec![], 0, &long);
            assert!(
                (resized.y - dragged.y).abs() <= 1.0,
                "grip moved from {grip:?} to {resized:?} after a 50-point drag"
            );
            let (replaced, _) = frame(vec![], 1, &short);
            assert!(replaced.y >= NotebookCellOutput::DEFAULT_PREVIEW_HEIGHT + 50.0);

            #[derive(facet::Facet)]
            struct Row {
                name: String,
            }
            let rows = (0..100)
                .map(|n| Row {
                    name: format!("row {n}"),
                })
                .collect::<Vec<_>>();
            let table = NotebookCellOutput::new(CliOutput::facet(rows), &scope)?;
            frame(vec![], 2, &table);
            let (start, _) = frame(vec![], 2, &table);
            frame(
                vec![Event::PointerMoved(start), button(start, true)],
                2,
                &table,
            );
            let end = start - vec2(0.0, 50.0);
            frame(vec![Event::PointerMoved(end)], 2, &table);
            frame(vec![button(end, false)], 2, &table);
            let (after, _) = frame(vec![], 2, &table);
            assert!(
                (after.y - end.y).abs() <= 1.0,
                "{start:?} -> {after:?}, expected {end:?}"
            );
            Ok(())
        })
    }

    #[tokio::test]
    async fn selected_fields_stay_typed_in_saved_and_reordered_projections() -> Result<()> {
        use cloud_terrastodon_azure::EntraGroupId;
        use cloud_terrastodon_execution::ExecutionOrigin;
        use cloud_terrastodon_shell::NotebookDataChange;
        use cloud_terrastodon_shell::NotebookDataCursor;
        use cloud_terrastodon_shell::NotebookEventKind;
        use cloud_terrastodon_shell::NotebookStore;
        use cloud_terrastodon_shell::ShellShapeType;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let (_, group) = selected_entra_group_fixture()?;
                let mut other = (*group).clone();
                other.id = "00000000-0000-0000-0000-000000000002".parse()?;
                let expected = other.id;
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut variables = ShellVariables::default();
                variables.store(CliOutput::facet(vec![group, Arc::new(other)]));
                let run = async |source: &str, variables: &mut ShellVariables| {
                    source
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook_with_variables(&executor, Some(variables), false)
                        .await?
                        .invoke_with_variables_mut(&executor, variables)
                        .await
                };
                run(
                    "$temp1 | select id, displayName, mailEnabled | var set projected",
                    &mut variables,
                )
                .await?;
                let dir = tempfile::tempdir()?;
                let store = NotebookStore::new(dir.path().join("notebooks"));
                let id = store.create("Projection", ExecutionOrigin::User)?.id;
                store.append_with_values(
                    id,
                    ExecutionOrigin::User,
                    NotebookEventKind::SaveVariable { name: "projected".into(), enabled: true },
                    &[NotebookDataChange::variable("projected".into(), &variables)],
                    &mut NotebookDataCursor::default(),
                )?;
                drop(variables);
                let bytes = std::fs::read_to_string(store.data_path(id))?;
                assert!(!bytes.contains("example-group@example.invalid"));
                let mut variables = store.restore_values(&store.snapshot(id, None)?)?;
                let schema = run("$projected | shape", &mut variables).await?;
                let types = schema.peek_facet().unwrap().get::<Vec<ShellShapeType>>()?;
                assert_eq!(
                    types[1]
                        .members
                        .iter()
                        .map(|field| field.type_name.as_str())
                        .collect::<Vec<_>>(),
                    ["EntraGroupId", "EntraGroupDisplayName", "Option<bool>"]
                );
                run(
                    concat!(
                        r#"$projected | where { $_.displayName == "Selected group" } | sort displayName"#,
                        " | reverse | limit 1 | select displayName, id | var set subset",
                    ),
                    &mut variables,
                )
                .await?;
                let record = run("$subset | select 0 | var set first", &mut variables).await?;
                let json = record
                    .render(Some(OutputFormat::Json), false, executor.cancellation())?
                    .unwrap();
                assert!(json.contains("displayName"));
                assert!(!json.contains("mail"));
                for source in ["$first | select id", "$subset | select id | select 0"] {
                    let id = run(source, &mut variables).await?;
                    assert_eq!(*id.peek_facet().unwrap().get::<EntraGroupId>()?, expected);
                }
                for source in [
                    "$first | select mail",
                    "$first | select mailEnabled",
                    "$subset | select 1",
                ] {
                    assert!(run(source, &mut variables).await.is_err(), "{source}");
                }
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn notebook_result_shape_keeps_projected_fields_across_presentations() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let (_, group) = selected_entra_group_fixture()?;
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut variables = ShellVariables::default();
                variables.store(CliOutput::facet(vec![group]));
                for source in [
                    "$temp1 | select id, displayName | limit 1",
                    "$temp1 | select id, displayName | limit 1 | as json",
                    "1; $temp1 | select id, displayName | limit 1",
                ] {
                    let plan = source
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook_with_variables(&executor, Some(&variables), false)
                        .await?;
                    let planned_shape = plan.output_shape().cloned();
                    let value = plan.invoke_with_variables(&executor, &variables).await?;
                    let mut cell = NotebookCellOutput::new(value, executor.cancellation())?;
                    cell.planned_shape = planned_shape;
                    let types = cell
                        .result_shape()
                        .unwrap()
                        .describe(2, executor.cancellation())?;
                    assert_eq!(types[0].type_name, "Vec<Record>", "{source}");
                    assert_eq!(types[1].members[0].type_name, "EntraGroupId");
                    assert_eq!(types[1].members[1].name, "displayName");
                }
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn explicit_formats_keep_typed_cell_results_available_for_reuse() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut variables = ShellVariables::default();
                variables.store(CliOutput::facet(vec!["known group".to_owned()]));
                for (expression, expected) in [
                    (
                        "$temp1 | format json",
                        OutputPresentation::Terminal(OutputFormat::Json),
                    ),
                    (
                        "$temp1 | as facet",
                        OutputPresentation::Terminal(OutputFormat::FacetPretty),
                    ),
                    (
                        "$temp1 | format text",
                        OutputPresentation::Terminal(OutputFormat::Text),
                    ),
                    ("$temp1 | format tree", OutputPresentation::Tree),
                    ("$temp1 | format rich", OutputPresentation::Rich),
                ] {
                    let output = expression
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook(&executor)
                        .await?
                        .invoke_with_variables_mut(&executor, &mut variables)
                        .await?;
                    let cell = NotebookCellOutput::new(output, executor.cancellation())?;
                    assert_eq!(cell.value.presentation(), Some(expected));
                    match (expected, &cell.rendered) {
                        (OutputPresentation::Terminal(expected), Some((format, rendered))) => {
                            let rendered = rendered.as_str();
                            assert_eq!(*format, expected);
                            assert!(rendered.contains("known group"));
                            assert!(!rendered.contains('\x1b'));
                            if expected == OutputFormat::Json {
                                assert_eq!(
                                    facet_json::from_str::<Vec<String>>(rendered)?,
                                    ["known group"]
                                );
                            }
                        }
                        (OutputPresentation::Rich | OutputPresentation::Tree, None) => (),
                        _ => panic!("unexpected rendered representation for {expression}"),
                    }
                    assert_eq!(
                        cell.value.peek_facet().unwrap().get::<Vec<String>>()?,
                        &["known group"]
                    );
                }
                Ok(())
            })
            .await
    }

    #[test]
    fn group_selection_fits_the_account_and_first_row_in_the_notebook_viewport() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let (account, group) = selected_entra_group_fixture()?;
            let cell = NotebookCellOutput::new(
                CliOutput::facet(ShellEntraGroupSelection::new(account, vec![group])),
                &scope,
            )?;
            let mut frame = Context::default().run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 360.0))),
                    ..Default::default()
                },
                |ui| {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.label("Result");
                            cell.show(
                                ui,
                                Id::new("result-height"),
                                false,
                                &scope,
                                |ui, selection| {
                                    assert_eq!(selection, account);
                                    ui.add_sized(
                                        vec2(160.0, ACCOUNT_CONTROL_HEIGHT),
                                        Label::new("Captured account"),
                                    );
                                },
                            );
                        });
                },
            );
            frame.textures_delta.clear();
            let visible_text = |label| {
                frame
                    .shapes
                    .iter()
                    .find_map(|clipped| match &clipped.shape {
                        Shape::Text(text) if text.galley.text() == label => {
                            let bounds = text.visual_bounding_rect();
                            clipped
                                .clip_rect
                                .contains(bounds.center())
                                .then_some(bounds)
                        }
                        _ => None,
                    })
            };
            let format = visible_text("Rich").unwrap();
            let card = visible_text("Captured account").unwrap();
            let row = visible_text("Selected group").unwrap();
            assert!(card.top() - format.bottom() < ACCOUNT_CONTROL_HEIGHT);
            assert!(row.top() > card.bottom());
            Ok(())
        })
    }

    #[tokio::test]
    async fn projected_groups_render_the_table_or_overview_without_an_account_card() -> Result<()> {
        CancellationToken::new().with_async_scope(async |scope| {
            let (account, group) = selected_entra_group_fixture()?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let mut variables = ShellVariables::default();
            variables.store(CliOutput::facet(ShellEntraGroupSelection::new(account, vec![group])));
            for (expression, expected_label, demo_mode) in [
                ("$temp1 | % groups | top 2", "Showing 1 of 1 entries", false),
                ("$temp1 | % groups | top | flat", "Object ID", false),
                ("var show temp1 | % groups[0]", "Object ID", false),
                ("$group = $temp1.groups[0]", "Object ID", false),
                ("$group", "Object ID", true),
            ] {
                let value = expression
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&executor)
                    .await?
                    .invoke_with_variables_mut(&executor, &mut variables)
                    .await?;
                let cell = NotebookCellOutput::new(value, executor.cancellation())?;
                let mut frame = Context::default().run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 360.0))),
                        ..Default::default()
                    },
                    |ui| {
                        cell.show(ui, Id::new("result-height"), demo_mode, executor.cancellation(), |_, _| panic!("unexpected account card"));
                    },
                );
                frame.textures_delta.clear();
                let has_text = |expected| {
                    frame.shapes.iter().any(|clipped| {
                        matches!(&clipped.shape, Shape::Text(text) if text.galley.text() == expected)
                    })
                };
                assert!(has_text(expected_label), "{expression}");
                assert_eq!(has_text("Selected group"), !demo_mode);
            }
            Ok(())
        }).await
    }

    #[test]
    fn account_sign_in_handoff_renders_rich_actions_and_respects_source_capabilities() -> Result<()>
    {
        use cloud_terrastodon_auth_types::AzureBearerAuthSource;
        use cloud_terrastodon_azure::AzureTenantId;

        CancellationToken::new().with_scope(|scope| {
            let tenant_id: AzureTenantId = "11111111-1111-4111-8111-111111111111".parse()?;
            let cli_selection = AzureBearerAuthenticationSelection {
                account_id: "22222222-2222-4222-8222-222222222222".parse()?,
                auth_source: AzureBearerAuthSource::AzureCli,
                tenant_id,
            };
            let handoff =
                NotebookAccountSignIn::new("admin".parse()?, cli_selection, false, false)?;
            let cell = NotebookCellOutput::new(CliOutput::facet(handoff.clone()), &scope)?;
            let context = Context::default();
            let draw = |events| {
                let mut action = None;
                let mut frame = context.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 360.0))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        action = cell.show(
                            ui,
                            Id::new("sign-in-height"),
                            false,
                            &scope,
                            |ui, selection| {
                                assert_eq!(selection, cli_selection);
                                ui.add_sized(
                                    vec2(160.0, ACCOUNT_CONTROL_HEIGHT),
                                    Label::new("Account badge"),
                                );
                            },
                        );
                    },
                );
                frame.textures_delta.clear();
                (frame, action)
            };
            let visible_label = |frame: &FullOutput, label| {
                frame
                    .shapes
                    .iter()
                    .find_map(|clipped| match &clipped.shape {
                        Shape::Text(text) if text.galley.text() == label => {
                            let center = text.visual_bounding_rect().center();
                            clipped.clip_rect.contains(center).then_some(center)
                        }
                        _ => None,
                    })
            };
            let click = |position, button| {
                draw(vec![
                    Event::PointerMoved(position),
                    Event::PointerButton {
                        pos: position,
                        button,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    },
                ]);
                draw(vec![
                    Event::PointerMoved(position),
                    Event::PointerButton {
                        pos: position,
                        button,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    },
                ])
                .1
            };

            let (frame, _) = draw(vec![]);
            assert!(visible_label(&frame, "Azure account sign-in").is_some());
            assert!(visible_label(&frame, "Account badge").is_some());
            assert!(visible_label(&frame, "Azure CLI").is_some());
            let open_pos = visible_label(&frame, "Open account page").unwrap();
            let sign_in_pos = visible_label(&frame, "Sign in").unwrap();

            assert!(matches!(
                click(open_pos, PointerButton::Primary),
                Some(NotebookOutputAction::OpenAccount {
                    authentication,
                    reauthenticate: false,
                    background: false,
                }) if authentication == cli_selection
            ));
            assert!(matches!(
                click(open_pos, PointerButton::Middle),
                Some(NotebookOutputAction::OpenAccount {
                    authentication,
                    reauthenticate: false,
                    background: true,
                }) if authentication == cli_selection
            ));
            let sign_in_action = click(sign_in_pos, PointerButton::Primary);
            let Some(NotebookOutputAction::StartAccountSignIn { status_id, sign_in }) =
                sign_in_action
            else {
                panic!("expected StartAccountSignIn action");
            };
            assert_eq!(sign_in, handoff.interactive_sign_in().unwrap());

            // A status message stored under `status_id` appears in the widget and clears on open.
            context.data_mut(|data| {
                data.insert_temp(status_id, "Already signed in.".to_owned());
            });
            let (frame, _) = draw(vec![]);
            assert!(visible_label(&frame, "Already signed in.").is_some());
            let _ = click(open_pos, PointerButton::Primary);
            let (frame, _) = draw(vec![]);
            assert!(visible_label(&frame, "Already signed in.").is_none());

            // Workload identity offers account navigation without an interactive sign-in button.
            let workload_selection = AzureBearerAuthenticationSelection {
                account_id: "33333333-3333-4333-8333-333333333333".parse()?,
                auth_source: AzureBearerAuthSource::WorkloadIdentity,
                tenant_id,
            };
            let workload =
                NotebookAccountSignIn::new("ci".parse()?, workload_selection, false, false)?;
            let workload_cell = NotebookCellOutput::new(CliOutput::facet(workload), &scope)?;
            let mut frame = Context::default().run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 360.0))),
                    ..Default::default()
                },
                |ui| {
                    workload_cell.show(ui, Id::new("workload-height"), false, &scope, |ui, _| {
                        ui.label("Workload badge");
                    });
                },
            );
            frame.textures_delta.clear();
            assert!(visible_label(&frame, "Open account page").is_some());
            assert!(visible_label(&frame, "Sign in").is_none());
            Ok(())
        })
    }

    #[tokio::test]
    async fn background_mapped_stream_renders_key_result_columns_and_object_inspector() -> Result<()>
    {
        use cloud_terrastodon_execution::ExecutionOrigin;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_origin(ExecutionOrigin::User);
                let mut variables = ShellVariables::default();
                variables.set(
                    "heard",
                    CliOutput::facet(vec![
                        std::result::Result::<String, String>::Ok("what time is it".to_owned()),
                        std::result::Result::<String, String>::Ok("hello world".to_owned()),
                    ]),
                )?;

                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                let _ = cloud_terrastodon_shell::with_stream_handler(
                    move |stream| {
                        let _ = tx.send(stream);
                    },
                    "$replies = $heard | ? | map --stable { $_ } | background"
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook_with_variables(&executor, Some(&variables), false)
                        .await?
                        .invoke_with_variables_mut(&executor, &mut variables),
                )
                .await?;
                let published = rx.recv().await.expect("published background stream");
                assert!(
                    published
                        .shape()
                        .as_ref()
                        .is_some_and(ShellPipelineShape::is_mapped_entries),
                    "background mapped stream must preserve mapped shape"
                );
                let mut cell = NotebookCellOutput::preview(
                    published.snapshot()?,
                    cloud_terrastodon_shell::stream_is_result(&published),
                );
                cell.attach_stream(&published);

                let ctx = Context::default();
                let draw = |events| {
                    let mut frame = ctx.run_ui(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 520.0))),
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            cell.show(
                                ui,
                                Id::new("mapped-stream-height"),
                                false,
                                executor.cancellation(),
                                |_, _| {},
                            );
                        },
                    );
                    frame.textures_delta.clear();
                    frame
                };
                let texts = |frame: &FullOutput| -> Vec<String> {
                    frame
                        .shapes
                        .iter()
                        .filter_map(|clipped| match &clipped.shape {
                            Shape::Text(text) => Some(text.galley.text().to_owned()),
                            _ => None,
                        })
                        .collect()
                };

                let collapsed = draw(vec![]);
                let collapsed_texts = texts(&collapsed);
                assert!(
                    collapsed_texts.iter().any(|t| t.starts_with("Key")),
                    "{collapsed_texts:?}"
                );
                assert!(
                    collapsed_texts.iter().any(|t| t.starts_with("Result")),
                    "{collapsed_texts:?}"
                );
                assert!(
                    collapsed_texts.iter().any(|t| t == "what time is it"),
                    "{collapsed_texts:?}"
                );
                assert!(
                    !collapsed_texts.iter().any(|t| t == "2 fields"),
                    "must not fall back to opaque 2 fields: {collapsed_texts:?}"
                );

                // Click `▸` on the first row and verify Summary | Rich | JSON switcher appears.
                let chevron = collapsed
                    .shapes
                    .iter()
                    .find_map(|clipped| match &clipped.shape {
                        Shape::Text(text) if text.galley.text() == "▸" => {
                            Some(text.visual_bounding_rect().center())
                        }
                        _ => None,
                    })
                    .expect("expand chevron on mapped stream row");
                for pressed in [true, false] {
                    draw(vec![
                        Event::PointerMoved(chevron),
                        Event::PointerButton {
                            pos: chevron,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ]);
                }
                let expanded = draw(vec![]);
                let expanded_texts = texts(&expanded);
                assert!(expanded_texts.iter().any(|t| t == "Summary"));
                assert!(expanded_texts.iter().any(|t| t == "Rich"));
                assert!(expanded_texts.iter().any(|t| t == "JSON"));
                Ok(())
            })
            .await
    }

    #[test]
    fn stream_results_discover_dynamic_columns_show_json_previews_and_expand_recursively()
    -> Result<()> {
        use facet_value::Value;

        CancellationToken::new().with_scope(|scope| {
            let rows: Vec<Value> = facet_json::from_str(
                r#"[
                    {
                        "id": "/subscriptions/00000000-0000-4000-8000-000000000001/resourceGroups/rg-1/providers/Microsoft.Compute/virtualMachineScaleSets/vmss-1",
                        "name": "vmss-1",
                        "type": "microsoft.compute/virtualmachinescalesets",
                        "sku": {"name": "Standard_B2s", "tier": "Standard", "capacity": 1},
                        "properties": {"provisioningState": "Succeeded"}
                    }
                ]"#,
            )?;
            let mut cell = NotebookCellOutput::new(CliOutput::facet(rows), &scope)?;
            cell.arrivals = vec![StreamArrival {
                ordinal: 1,
                received_at: jiff::Timestamp::UNIX_EPOCH,
            }];

            let ctx = Context::default();
            let draw = |events| {
                let mut frame = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 560.0))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        cell.show(ui, Id::new("arg-stream-height"), false, &scope, |_, _| {});
                    },
                );
                frame.textures_delta.clear();
                frame
            };
            let texts = |frame: &FullOutput| -> Vec<String> {
                frame
                    .shapes
                    .iter()
                    .filter_map(|clipped| match &clipped.shape {
                        Shape::Text(text) => Some(text.galley.text().to_owned()),
                        _ => None,
                    })
                    .collect()
            };

            let collapsed = draw(vec![]);
            let collapsed_texts = texts(&collapsed);
            for expected_col in ["Ordinal", "Received", "Id", "Name", "Type", "Sku", "Properties"] {
                assert!(
                    collapsed_texts.iter().any(|t| t.starts_with(expected_col)),
                    "missing header {expected_col:?} in {collapsed_texts:?}"
                );
            }
            assert!(
                collapsed_texts
                    .iter()
                    .any(|t| t.contains(r#"{"name":"Standard_B2s","tier":"Standard","capacity":1}"#)),
                "expected compact JSON preview in sku column: {collapsed_texts:?}"
            );
            assert!(
                !collapsed_texts
                    .iter()
                    .any(|t| t == "3 fields" || t == "1 fields"),
                "must not render opaque field count: {collapsed_texts:?}"
            );

            // Expand the row into ReflectedObjectInspector (`Rich` mode).
            let chevron = collapsed
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Text(text) if text.galley.text() == "▸" => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .expect("outer row expand chevron");
            for pressed in [true, false] {
                draw(vec![
                    Event::PointerMoved(chevron),
                    Event::PointerButton {
                        pos: chevron,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            let expanded = draw(vec![]);
            let expanded_texts = texts(&expanded);
            assert!(
            expanded_texts.iter().any(|t| t == "Field"),
                "{expanded_texts:?}"
            );
            assert!(
                expanded_texts.iter().any(|t| t == "Data type"),
                "{expanded_texts:?}"
            );
            assert!(
                expanded_texts.iter().any(|t| t == "sku"),
                "{expanded_texts:?}"
            );

            // Click the nested `▸` expander on `sku` inside ReflectedObjectInspector.
            let nested_chevron = expanded
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Text(text) if text.galley.text() == "▸" => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .expect("nested sku expand chevron");
            for pressed in [true, false] {
                draw(vec![
                    Event::PointerMoved(nested_chevron),
                    Event::PointerButton {
                        pos: nested_chevron,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            let deeply_expanded = draw(vec![]);
            let deep_texts = texts(&deeply_expanded);
            assert!(
                deep_texts.iter().any(|t| t == "Standard_B2s"),
                "{deep_texts:?}"
            );
            assert!(
                deep_texts.iter().any(|t| t == "Standard"),
                "{deep_texts:?}"
            );
            Ok(())
        })
    }
}
