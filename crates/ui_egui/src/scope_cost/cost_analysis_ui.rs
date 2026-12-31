use crate::app::MyApp;
use crate::diagnostic_page::show_diagnostic;
use crate::portal_filter_chip::portal_filter_chip;
use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_tab_open::PortalTabOpen;
use crate::response_tooltip::ResponseTooltip;
use crate::scope_cost::cost_analysis_query_key::CostAnalysisQueryKey;
use crate::scope_cost::cost_analysis_state::CostAnalysisState;
use crate::scope_cost::cost_analysis_table_ui::show_cost_analysis_table;
use crate::scope_cost::cost_breakdown_cards_ui::show_cost_breakdown_cards;
use crate::scope_cost::cost_chart_kind::CostChartKind;
use crate::scope_cost::cost_chart_painter::paint_area_cost_chart;
use crate::scope_cost::cost_chart_painter::paint_stacked_bar_cost_chart;
use crate::scope_cost::cost_cli_command::cost_query_cli_command;
use crate::scope_cost::cost_forecast_summary::CostForecastSummary;
use crate::scope_cost::cost_formatting::budget_time_grain_suffix;
use crate::scope_cost::cost_formatting::format_currency;
use crate::scope_cost::cost_formatting::format_date_span;
use crate::scope_cost::cost_granularity_option::CostGranularityOption;
use crate::scope_cost::cost_group_by_option::CostGroupByOption;
use crate::scope_cost::cost_grouping_bucket::CostGroupingBucket;
use crate::scope_cost::cost_stacked_series::CostStackedSeries;
use crate::scope_cost::cost_stacked_series::DEFAULT_MAX_STACKED_SERIES;
use crate::scope_cost::scope_cost_loaders::ensure_cost_analysis_loaded;
use crate::ui_theme_colors::UiThemeColors;
use cloud_terrastodon_azure::AzureBudget;
use cloud_terrastodon_azure::AzureCostForecastRow;
use cloud_terrastodon_azure::AzureCostRow;
use cloud_terrastodon_azure::CostManagementExportType;
use cloud_terrastodon_azure::CostManagementTimeframeType;
use cloud_terrastodon_azure::Scope;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_command::app_work::Loadable;
use eframe::egui::Button;
use eframe::egui::CollapsingHeader;
use eframe::egui::Color32;
use eframe::egui::CornerRadius;
use eframe::egui::CursorIcon;
use eframe::egui::Id;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use std::collections::HashMap;
use std::time::Duration;
use std::time::Instant;

/// Azure Portal-style Cost Analysis blade for Management Group, Subscription, and Resource Group scopes.
pub(crate) fn scope_cost_analysis_ui(app: &mut MyApp, ui: &mut Ui, scope: &PortalResourceScope) {
    ensure_cost_analysis_loaded(app, scope, false);

    let mut state = app.azure.scope_cost.analysis_state_mut(scope).clone();
    let query_key = state.query_key(scope);
    let period_key = state.period_key(scope);
    let service_rg_key = CostAnalysisQueryKey {
        period: period_key.clone(),
        grouping_bucket: CostGroupingBucket::ServiceAndResourceGroup,
    };

    let fallback_subscription = fallback_subscription_id(scope);
    let resource_locations = build_resource_location_index(app);
    let authentication = app.ready_azure_authentication();
    let account_alias = authentication
        .and_then(|selection| {
            app.account_picker
                .catalogue
                .as_ref()
                .ok()?
                .by_id(selection.account_id)
                .ok()
        })
        .map(|profile| profile.alias.clone());
    let cli_command = cost_query_cli_command(scope, &state, authentication, account_alias.as_ref())
        .ok()
        .flatten();

    let table_id = ui.make_persistent_id(("cost-analysis", app.azure.account_generation, scope));
    let any_loading = matches!(
        app.azure.scope_cost.cost_rows.get(&query_key),
        Some(Loadable::Loading { .. })
    ) || matches!(
        app.azure.scope_cost.forecasts.get(&period_key),
        Some(Loadable::Loading { .. })
    ) || matches!(
        app.azure.scope_cost.budgets.get(scope),
        Some(Loadable::Loading { .. })
    );

    let (refresh_clicked, query_inputs_changed) =
        show_controls_bar(ui, &mut state, any_loading, cli_command.as_deref());

    if let Some(error) = &state.custom_date_error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }

    let filter_changed = show_active_filter_pills(ui, &mut state);
    ui.add_space(4.0);

    let mut open_target = None;
    let mut retry_clicked = false;
    let primary_has_locations;

    match app.azure.scope_cost.cost_rows.get(&query_key) {
        Some(Loadable::Loaded {
            value: primary_rows,
            ..
        }) => {
            primary_has_locations = primary_rows.iter().any(|row| row.location.is_some());
            let service_rg_rows = app
                .azure
                .scope_cost
                .cost_rows
                .get(&service_rg_key)
                .and_then(Loadable::as_loaded)
                .map(|rows| rows.as_slice());
            let location_loadable = app.azure.scope_cost.location_breakdowns.get(&period_key);
            let forecast_loadable = app.azure.scope_cost.forecasts.get(&period_key);
            let budgets_loadable = app.azure.scope_cost.budgets.get(scope);
            let forecast_rows = forecast_loadable
                .and_then(Loadable::as_loaded)
                .map(|rows| rows.as_slice());
            let forecast_loading = matches!(forecast_loadable, Some(Loadable::Loading { .. }));
            let budgets = budgets_loadable
                .and_then(Loadable::as_loaded)
                .map(|rows| rows.as_slice())
                .unwrap_or(&[]);
            let budgets_loading = matches!(budgets_loadable, Some(Loadable::Loading { .. }));
            let location_rows = location_loadable
                .and_then(Loadable::as_loaded)
                .map(|rows| rows.as_slice());
            let location_loading = matches!(location_loadable, Some(Loadable::Loading { .. }));

            open_target = render_cost_analysis_view(
                ui,
                table_id,
                &mut state,
                primary_rows,
                service_rg_rows,
                location_rows,
                location_loading,
                forecast_rows,
                forecast_loading,
                budgets,
                budgets_loading,
                fallback_subscription,
                &resource_locations,
            );
        }
        Some(Loadable::Failed { error, .. }) => {
            primary_has_locations = true;
            ui.label("Could not load Azure Cost Management data for this scope.");
            retry_clicked = ui.button("Retry").clicked();
            ui.collapsing("Error details", |ui| {
                show_diagnostic(ui, error);
            });
        }
        None | Some(Loadable::NotLoaded | Loadable::Loading { .. }) => {
            primary_has_locations = true;
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading Azure cost analysis…");
            });
        }
    }

    // If the user clicked a Location breakdown item while the active rows lacked location
    // metadata, switch grouping to Location so the location filter applies cleanly.
    let mut switched_for_location = false;
    if state.filter.location.is_some()
        && !primary_has_locations
        && state.group_by != CostGroupByOption::Location
    {
        state.group_by = CostGroupByOption::Location;
        switched_for_location = true;
    }

    app.azure
        .scope_cost
        .analysis_states
        .insert(scope.clone(), state);

    if refresh_clicked || retry_clicked {
        ensure_cost_analysis_loaded(app, scope, true);
    } else if query_inputs_changed || switched_for_location {
        ensure_cost_analysis_loaded(app, scope, false);
    }
    if filter_changed {
        ui.ctx().request_repaint();
    }
    if let Some(open) = open_target {
        open.apply(app);
    }
}

/// Pure, headless-testable Cost Analysis content renderer (KPI strip + active chart/table +
/// 3 side-by-side Tufte horizontal proportional breakdown cards).
#[expect(
    clippy::too_many_arguments,
    reason = "Headless renderer accepts explicit UI, state, loaded cost/forecast/budget slices, loading flags, subscription fallback, and location lookup"
)]
pub(crate) fn render_cost_analysis_view(
    ui: &mut Ui,
    table_id: Id,
    state: &mut CostAnalysisState,
    primary_rows: &[AzureCostRow],
    service_rg_rows: Option<&[AzureCostRow]>,
    location_rows: Option<&[AzureCostRow]>,
    location_loading: bool,
    forecast_rows: Option<&[AzureCostForecastRow]>,
    forecast_loading: bool,
    budgets: &[AzureBudget],
    budgets_loading: bool,
    fallback_subscription: Option<SubscriptionId>,
    resource_locations: &HashMap<String, String>,
) -> Option<PortalTabOpen> {
    let filtered_rows: Vec<AzureCostRow> = if state.filter.is_empty() {
        primary_rows.to_vec()
    } else {
        primary_rows
            .iter()
            .filter(|row| state.filter.matches_row(row, state.group_by))
            .cloned()
            .collect()
    };

    let unfiltered_total: f64 = primary_rows
        .iter()
        .filter(|row| row.cost.is_finite())
        .map(|row| row.cost)
        .sum();
    let forecast_for_view = state.filter.is_empty().then_some(forecast_rows).flatten();
    let summary =
        CostForecastSummary::from_rows(&filtered_rows, forecast_for_view, state.granularity);
    let active_budget = select_active_budget(budgets);
    let budget_reference =
        active_budget.map(|budget| (budget.name.as_str(), budget.properties.amount));

    show_kpi_summary_strip(
        ui,
        state.cost_type,
        &summary,
        (!state.filter.is_empty()).then_some(unfiltered_total),
        forecast_loading && state.filter.is_empty(),
        active_budget,
        budgets_loading,
    );
    ui.add_space(6.0);
    subtle_divider(ui);
    ui.add_space(6.0);

    match state.chart {
        CostChartKind::Area => {
            ScrollArea::vertical()
                .id_salt(table_id.with("area-scroll"))
                .show(ui, |ui| {
                    paint_area_cost_chart(ui, &summary, state.granularity, budget_reference);
                    ui.add_space(12.0);
                    show_cost_breakdown_cards(
                        ui,
                        primary_rows,
                        service_rg_rows,
                        location_rows,
                        location_loading,
                        fallback_subscription,
                        &mut state.filter,
                    )
                })
                .inner
        }
        CostChartKind::StackedBars => {
            let stacked = CostStackedSeries::from_rows(
                &filtered_rows,
                state.group_by,
                state.granularity,
                DEFAULT_MAX_STACKED_SERIES,
            );
            ScrollArea::vertical()
                .id_salt(table_id.with("stacked-scroll"))
                .show(ui, |ui| {
                    if let Some(toggled_series) = paint_stacked_bar_cost_chart(
                        ui,
                        &stacked,
                        state.granularity,
                        state.filter.legend_series.as_deref(),
                        budget_reference,
                    ) {
                        if state
                            .filter
                            .legend_series
                            .as_deref()
                            .is_some_and(|existing| existing.eq_ignore_ascii_case(&toggled_series))
                        {
                            state.filter.legend_series = None;
                        } else {
                            state.filter.legend_series = Some(toggled_series);
                        }
                    }
                    ui.add_space(12.0);
                    show_cost_breakdown_cards(
                        ui,
                        primary_rows,
                        service_rg_rows,
                        location_rows,
                        location_loading,
                        fallback_subscription,
                        &mut state.filter,
                    )
                })
                .inner
        }
        CostChartKind::Table => {
            let mut open = None;
            CollapsingHeader::new("Dimension breakdowns")
                .id_salt(table_id.with("table-breakdowns"))
                .default_open(false)
                .show(ui, |ui| {
                    open = show_cost_breakdown_cards(
                        ui,
                        primary_rows,
                        service_rg_rows,
                        location_rows,
                        location_loading,
                        fallback_subscription,
                        &mut state.filter,
                    );
                });
            ui.add_space(4.0);
            let table_open = show_cost_analysis_table(
                ui,
                table_id,
                &filtered_rows,
                state.group_by,
                state.granularity,
                fallback_subscription,
                resource_locations,
            );
            open.or(table_open)
        }
    }
}

fn show_controls_bar(
    ui: &mut Ui,
    state: &mut CostAnalysisState,
    is_loading: bool,
    cli_command: Option<&str>,
) -> (bool, bool) {
    let mut refresh_clicked = false;
    let mut query_inputs_changed = false;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);

        // Timeframe selector
        let timeframe_label = if state.timeframe == CostManagementTimeframeType::Custom {
            match (state.applied_custom_from, state.applied_custom_to) {
                (Some(from), Some(to)) => format!("Timeframe · {from} – {to}"),
                _ => "Timeframe · Custom".to_owned(),
            }
        } else {
            format!(
                "Timeframe · {}",
                CostAnalysisState::timeframe_label(state.timeframe)
            )
        };
        portal_filter_chip(ui, timeframe_label, |ui| {
            for choice in CostAnalysisState::TIMEFRAMES {
                if ui
                    .selectable_label(
                        state.timeframe == choice,
                        CostAnalysisState::timeframe_label(choice),
                    )
                    .clicked()
                {
                    if state.timeframe != choice {
                        state.timeframe = choice;
                        state.custom_date_error = None;
                        if choice != CostManagementTimeframeType::Custom {
                            query_inputs_changed = true;
                        }
                    }
                    ui.close();
                }
            }
        });

        // Group by selector
        portal_filter_chip(ui, format!("Group by · {}", state.group_by.label()), |ui| {
            for choice in CostGroupByOption::ALL {
                if ui
                    .selectable_label(state.group_by == choice, choice.label())
                    .clicked()
                {
                    if state.group_by != choice {
                        let old_bucket = state.group_by.query_bucket();
                        state.group_by = choice;
                        state.filter.legend_series = None;
                        if choice.query_bucket() != old_bucket {
                            query_inputs_changed = true;
                        }
                    }
                    ui.close();
                }
            }
        });

        // Granularity selector (purely local aggregation!)
        portal_filter_chip(
            ui,
            format!("Granularity · {}", state.granularity.label()),
            |ui| {
                for choice in CostGranularityOption::ALL {
                    if ui
                        .selectable_label(state.granularity == choice, choice.label())
                        .clicked()
                    {
                        state.granularity = choice;
                        ui.close();
                    }
                }
            },
        );

        // Cost type selector
        portal_filter_chip(
            ui,
            format!(
                "Metric · {}",
                CostAnalysisState::cost_type_label(state.cost_type)
            ),
            |ui| {
                for choice in CostAnalysisState::COST_TYPES {
                    if ui
                        .selectable_label(
                            state.cost_type == choice,
                            CostAnalysisState::cost_type_label(choice),
                        )
                        .clicked()
                    {
                        if state.cost_type != choice {
                            state.cost_type = choice;
                            query_inputs_changed = true;
                        }
                        ui.close();
                    }
                }
            },
        );

        // Chart / View segmented toggle
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for kind in CostChartKind::ALL {
                let selected = state.chart == kind;
                let fill = if selected {
                    UiThemeColors::nav_item_fill(ui.visuals(), true)
                } else {
                    Color32::TRANSPARENT
                };
                let stroke = Stroke::new(1.0, UiThemeColors::subtle_border_color(ui.visuals()));
                let text = if selected {
                    RichText::new(kind.label()).strong()
                } else {
                    RichText::new(kind.label())
                };
                if ui
                    .add(
                        Button::new(text)
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(4)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    state.chart = kind;
                }
            }
        });

        // Refresh + Copy CLI actions
        if ui
            .add_enabled(!is_loading, Button::new("Refresh"))
            .tooltip_above("Invalidate cached Cost Management responses and reload")
            .clicked()
        {
            refresh_clicked = true;
        }

        let show_copied = state
            .copied_feedback_until
            .is_some_and(|until| Instant::now() < until);
        let copy_label = if show_copied {
            "Copied CLI"
        } else {
            "Copy CLI"
        };
        let copy_button = ui
            .add_enabled(cli_command.is_some(), Button::new(copy_label))
            .tooltip_above(cli_command.unwrap_or("CLI command unavailable for this scope"));
        if copy_button.clicked()
            && let Some(command) = cli_command
        {
            ui.ctx().copy_text(command.to_owned());
            state.copied_feedback_until = Some(Instant::now() + Duration::from_secs(2));
        }
    });

    // Inline Custom date editors when Custom timeframe is selected
    if state.timeframe == CostManagementTimeframeType::Custom {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("From:");
            let from_resp = ui.add(
                TextEdit::singleline(&mut state.custom_from_input)
                    .hint_text("YYYY-MM-DD")
                    .desired_width(96.0),
            );
            ui.label("To:");
            let to_resp = ui.add(
                TextEdit::singleline(&mut state.custom_to_input)
                    .hint_text("YYYY-MM-DD")
                    .desired_width(96.0),
            );
            let enter_pressed = (from_resp.lost_focus() || to_resp.lost_focus())
                && ui.input(|input| input.key_pressed(eframe::egui::Key::Enter));
            if (ui.button("Apply dates").clicked() || enter_pressed) && state.apply_custom_dates() {
                query_inputs_changed = true;
            }
        });
    }

    (refresh_clicked, query_inputs_changed)
}

fn show_active_filter_pills(ui: &mut Ui, state: &mut CostAnalysisState) -> bool {
    if state.filter.is_empty() {
        return false;
    }
    let mut changed = false;
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.weak("Filtered:");
        if let Some(service) = state.filter.service_name.clone()
            && ui
                .small_button(format!("Service: {service} ×"))
                .tooltip_above("Remove Service filter")
                .clicked()
        {
            state.filter.service_name = None;
            changed = true;
        }
        if let Some(location) = state.filter.location.clone()
            && ui
                .small_button(format!("Location: {location} ×"))
                .tooltip_above("Remove Location filter")
                .clicked()
        {
            state.filter.location = None;
            changed = true;
        }
        if let Some(rg) = state.filter.resource_group.clone()
            && ui
                .small_button(format!("Resource group: {rg} ×"))
                .tooltip_above("Remove Resource group filter")
                .clicked()
        {
            state.filter.resource_group = None;
            changed = true;
        }
        if let Some(series) = state.filter.legend_series.clone()
            && ui
                .small_button(format!("Series: {series} ×"))
                .tooltip_above("Remove legend series filter")
                .clicked()
        {
            state.filter.legend_series = None;
            changed = true;
        }
        if ui.small_button("Clear all").clicked() {
            state.filter.clear();
            changed = true;
        }
    });
    changed
}

fn show_kpi_summary_strip(
    ui: &mut Ui,
    cost_type: CostManagementExportType,
    summary: &CostForecastSummary,
    unfiltered_total: Option<f64>,
    forecast_loading: bool,
    active_budget: Option<&AzureBudget>,
    budgets_loading: bool,
) {
    let dark = ui.visuals().dark_mode;
    let dates: Vec<String> = summary
        .actual_points
        .iter()
        .filter(|point| point.date != "Total")
        .map(|point| point.date.clone())
        .collect();
    let date_span = format_date_span(&dates);
    let warning_color = if dark {
        Color32::from_rgb(240, 128, 112)
    } else {
        Color32::from_rgb(197, 15, 31)
    };
    let caution_color = if dark {
        Color32::from_rgb(240, 178, 84)
    } else {
        Color32::from_rgb(176, 98, 0)
    };

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(24.0, 8.0);

        // 1. Actual / Amortized cost KPI
        ui.vertical(|ui| {
            ui.label(
                RichText::new(CostAnalysisState::cost_type_label(cost_type))
                    .small()
                    .weak(),
            );
            ui.label(
                RichText::new(format_currency(summary.actual_total, &summary.currency))
                    .size(24.0)
                    .strong(),
            );
            if let Some(total) = unfiltered_total {
                ui.weak(format!(
                    "Filtered of {}",
                    format_currency(total, &summary.currency)
                ));
            } else if let Some(span) = &date_span {
                ui.weak(span);
            }
        });

        kpi_separator(ui);

        // 2. Forecast KPI
        ui.vertical(|ui| {
            ui.label(RichText::new("Forecast").small().weak());
            if forecast_loading && summary.total_forecast.is_none() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.weak("Forecasting…");
                });
            } else if let Some(forecast) = summary.total_forecast {
                let exceeds_budget = active_budget.is_some_and(|budget| {
                    budget.properties.amount > 0.0 && forecast > budget.properties.amount
                });
                let mut text = RichText::new(format_currency(forecast, &summary.currency))
                    .size(24.0)
                    .strong();
                if exceeds_budget {
                    text = text.color(warning_color);
                }
                ui.label(text);
                if let Some(budget) = active_budget
                    && budget.properties.amount > 0.0
                {
                    let pct = (forecast / budget.properties.amount) * 100.0;
                    if exceeds_budget {
                        ui.label(
                            RichText::new(format!("{pct:.0}% of budget (projected overrun)"))
                                .small()
                                .color(warning_color),
                        );
                    } else {
                        ui.weak(format!("{pct:.0}% of budget"));
                    }
                } else {
                    ui.weak("Projected period total");
                }
            } else {
                ui.label(RichText::new("—").size(24.0).weak());
                ui.weak("Unavailable for selection");
            }
        });

        kpi_separator(ui);

        // 3. Active Budget KPI
        ui.vertical(|ui| {
            if budgets_loading && active_budget.is_none() {
                ui.label(RichText::new("Active budget").small().weak());
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.weak("Loading budgets…");
                });
            } else if let Some(budget) = active_budget {
                let currency = budget
                    .currency()
                    .filter(|c| !c.trim().is_empty())
                    .unwrap_or(&summary.currency);
                let suffix = budget_time_grain_suffix(&budget.properties.time_grain);
                ui.label(
                    RichText::new(format!("Budget · {}", budget.name))
                        .small()
                        .weak(),
                );
                let amount_label = if suffix.is_empty() {
                    format_currency(budget.properties.amount, currency)
                } else {
                    format!(
                        "{} {suffix}",
                        format_currency(budget.properties.amount, currency)
                    )
                };
                ui.label(RichText::new(amount_label).size(24.0).strong());

                let used_pct = budget.percent_used().or_else(|| {
                    (budget.properties.amount > 0.0)
                        .then_some((summary.actual_total / budget.properties.amount) * 100.0)
                });
                if let Some(pct) = used_pct {
                    let forecast_over =
                        summary.total_forecast.is_some_and(|f| {
                            budget.properties.amount > 0.0 && f > budget.properties.amount
                        }) || budget.percent_forecasted().is_some_and(|p| p > 100.0);
                    let status_color = if pct >= 100.0 {
                        warning_color
                    } else if pct >= 80.0 || forecast_over {
                        caution_color
                    } else {
                        ui.visuals().weak_text_color()
                    };
                    ui.horizontal(|ui| {
                        let (bar_rect, _) =
                            ui.allocate_exact_size(Vec2::new(72.0, 6.0), Sense::hover());
                        let track = if dark {
                            Color32::from_gray(58)
                        } else {
                            Color32::from_gray(222)
                        };
                        let bar_fill = if pct >= 100.0 {
                            warning_color
                        } else if pct >= 80.0 || forecast_over {
                            caution_color
                        } else if dark {
                            Color32::from_rgb(56, 168, 232)
                        } else {
                            Color32::from_rgb(0, 120, 212)
                        };
                        let painter = ui.painter();
                        painter.rect_filled(bar_rect, CornerRadius::same(2), track);
                        let ratio = (pct / 100.0).clamp(0.0, 1.0) as f32;
                        if ratio > 0.0 {
                            painter.rect_filled(
                                Rect::from_min_size(
                                    bar_rect.min,
                                    Vec2::new(
                                        (bar_rect.width() * ratio).max(2.0),
                                        bar_rect.height(),
                                    ),
                                ),
                                CornerRadius::same(2),
                                bar_fill,
                            );
                        }
                        ui.label(
                            RichText::new(format!("{pct:.1}% used"))
                                .small()
                                .color(status_color),
                        );
                    });
                }
            } else {
                ui.label(RichText::new("Active budget").small().weak());
                ui.label(RichText::new("None").size(24.0).weak());
                ui.weak("No budget configured");
            }
        });
    });
}

fn kpi_separator(ui: &mut Ui) {
    let (_, rect) = ui.allocate_space(Vec2::new(1.0, 48.0));
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        Stroke::new(1.0, UiThemeColors::subtle_border_color(ui.visuals())),
    );
}

fn subtle_divider(ui: &mut Ui) {
    let (_, rect) = ui.allocate_space(Vec2::new(ui.available_width(), 2.0));
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, UiThemeColors::subtle_border_color(ui.visuals())),
    );
}

fn select_active_budget(budgets: &[AzureBudget]) -> Option<&AzureBudget> {
    budgets
        .iter()
        .find(|budget| {
            budget.properties.category.eq_ignore_ascii_case("Cost")
                && matches!(
                    budget.properties.time_grain.to_ascii_lowercase().as_str(),
                    "monthly" | "billingmonth"
                )
        })
        .or_else(|| {
            budgets
                .iter()
                .find(|budget| budget.properties.category.eq_ignore_ascii_case("Cost"))
        })
        .or_else(|| budgets.first())
}

fn fallback_subscription_id(scope: &PortalResourceScope) -> Option<SubscriptionId> {
    match scope {
        PortalResourceScope::Subscription(id) => Some(*id),
        PortalResourceScope::ResourceGroup(id) => Some(id.subscription_id),
        _ => None,
    }
}

fn build_resource_location_index(app: &MyApp) -> HashMap<String, String> {
    let Some(resources) = app.azure.resources.as_loaded() else {
        return HashMap::new();
    };
    resources
        .iter()
        .filter_map(|resource| {
            resource.location.as_ref().map(|location| {
                (
                    resource.id.expanded_form().to_ascii_lowercase(),
                    location.to_string(),
                )
            })
        })
        .collect()
}
