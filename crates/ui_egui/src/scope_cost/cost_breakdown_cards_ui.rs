use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::response_tooltip::ResponseTooltip;
use crate::scope_cost::cost_analysis_filter::CostAnalysisFilter;
use crate::scope_cost::cost_breakdown_dimension::CostBreakdownDimension;
use crate::scope_cost::cost_breakdown_item::CostBreakdownItem;
use crate::scope_cost::cost_formatting::format_currency;
use crate::ui_theme_colors::UiThemeColors;
use cloud_terrastodon_azure::AzureCostRow;
use cloud_terrastodon_azure::SubscriptionId;
use eframe::egui::Align2;
use eframe::egui::Color32;
use eframe::egui::CornerRadius;
use eframe::egui::CursorIcon;
use eframe::egui::FontId;
use eframe::egui::Frame;
use eframe::egui::Margin;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eframe::egui::Vec2;

const MAX_VISIBLE_BREAKDOWN_ITEMS: usize = 6;

/// Render three side-by-side Tufte horizontal proportional bar cards for
/// `Service name`, `Location`, and `Resource group`.
///
/// Clicking any row toggles that dimension filter; middle-clicking or Ctrl-clicking
/// a Resource group row opens that resource group in a background tab.
pub(crate) fn show_cost_breakdown_cards(
    ui: &mut Ui,
    primary_rows: &[AzureCostRow],
    service_rg_rows: Option<&[AzureCostRow]>,
    location_rows: Option<&[AzureCostRow]>,
    location_loading: bool,
    fallback_subscription: Option<SubscriptionId>,
    filter: &mut CostAnalysisFilter,
) -> Option<PortalTabOpen> {
    let service_source = if primary_rows.iter().any(|r| r.service_name.is_some()) {
        primary_rows
    } else {
        service_rg_rows.unwrap_or(primary_rows)
    };
    let rg_source = if primary_rows
        .iter()
        .any(|r| r.resource_group.is_some() || r.resource_id.is_some())
    {
        primary_rows
    } else {
        service_rg_rows.unwrap_or(primary_rows)
    };
    let location_source = if primary_rows.iter().any(|r| r.location.is_some()) {
        primary_rows
    } else {
        location_rows.unwrap_or(&[])
    };

    let available = ui.available_width();
    let columns = if available >= 760.0 {
        3
    } else if available >= 480.0 {
        2
    } else {
        1
    };
    let gap = 12.0_f32;
    let card_width = ((available - gap * ((columns - 1) as f32)) / (columns as f32)).max(210.0);

    let mut open = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
        let cards = [
            (CostBreakdownDimension::ServiceName, service_source, false),
            (
                CostBreakdownDimension::Location,
                location_source,
                location_loading && location_source.is_empty(),
            ),
            (CostBreakdownDimension::ResourceGroup, rg_source, false),
        ];
        for (dimension, source_rows, is_loading) in cards {
            let result = show_single_breakdown_card(
                ui,
                dimension,
                source_rows,
                is_loading,
                card_width,
                fallback_subscription,
                filter,
            );
            if open.is_none() {
                open = result;
            }
        }
    });
    open
}

fn show_single_breakdown_card(
    ui: &mut Ui,
    dimension: CostBreakdownDimension,
    rows: &[AzureCostRow],
    is_loading: bool,
    width: f32,
    fallback_subscription: Option<SubscriptionId>,
    filter: &mut CostAnalysisFilter,
) -> Option<PortalTabOpen> {
    let dark = ui.visuals().dark_mode;
    let border = UiThemeColors::subtle_border_color(ui.visuals());
    let fill = UiThemeColors::subtle_card_fill(ui.visuals());
    let bar_accent = match dimension {
        CostBreakdownDimension::ServiceName => {
            if dark {
                Color32::from_rgb(75, 168, 240)
            } else {
                Color32::from_rgb(0, 120, 212)
            }
        }
        CostBreakdownDimension::Location => {
            if dark {
                Color32::from_rgb(54, 197, 179)
            } else {
                Color32::from_rgb(0, 130, 114)
            }
        }
        CostBreakdownDimension::ResourceGroup => {
            if dark {
                Color32::from_rgb(145, 140, 230)
            } else {
                Color32::from_rgb(92, 87, 166)
            }
        }
    };
    let track_fill = if dark {
        Color32::from_gray(46)
    } else {
        Color32::from_gray(232)
    };

    let (currency, _total, items) =
        CostBreakdownItem::aggregate(rows, dimension, fallback_subscription);
    let active_value = match dimension {
        CostBreakdownDimension::ServiceName => filter.service_name.as_deref(),
        CostBreakdownDimension::Location => filter.location.as_deref(),
        CostBreakdownDimension::ResourceGroup => filter.resource_group.as_deref(),
    }
    .map(str::to_owned);

    let mut open = None;
    let mut clicked_label: Option<String> = None;

    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width((width - 26.0).max(180.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new(dimension.title()).strong());
                if active_value.is_some()
                    && ui
                        .small_button("Clear")
                        .tooltip_above("Clear this dimension filter")
                        .clicked()
                {
                    match dimension {
                        CostBreakdownDimension::ServiceName => filter.service_name = None,
                        CostBreakdownDimension::Location => filter.location = None,
                        CostBreakdownDimension::ResourceGroup => filter.resource_group = None,
                    }
                }
            });
            ui.add_space(6.0);

            if is_loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.weak("Loading breakdown…");
                });
                return;
            }
            if items.is_empty() {
                ui.weak("No breakdown data for this period.");
                return;
            }

            let visible_count = items.len().min(MAX_VISIBLE_BREAKDOWN_ITEMS);
            let max_item_cost = items
                .first()
                .map(|item| item.cost.abs())
                .unwrap_or(1.0)
                .max(1e-6);

            for item in &items[..visible_count] {
                let selected = active_value
                    .as_deref()
                    .is_some_and(|active| active.eq_ignore_ascii_case(&item.label));
                let row_height = 28.0_f32;
                let (rect, response) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), row_height),
                    Sense::click(),
                );
                let response = response.on_hover_cursor(CursorIcon::PointingHand);
                let painter = ui.painter().with_clip_rect(rect);

                if selected {
                    painter.rect_filled(
                        rect,
                        CornerRadius::same(3),
                        UiThemeColors::nav_item_fill(ui.visuals(), true),
                    );
                } else if response.hovered() {
                    painter.rect_filled(
                        rect,
                        CornerRadius::same(3),
                        UiThemeColors::subtle_hover_fill(ui.visuals()),
                    );
                }

                let inner = rect.shrink2(Vec2::new(4.0, 2.0));
                let value_text = format!(
                    "{} ({:.0}%)",
                    format_currency(item.cost, &currency),
                    item.share * 100.0
                );
                painter.text(
                    Pos2::new(inner.left(), inner.top() + 7.0),
                    Align2::LEFT_CENTER,
                    truncate_label(&item.label, 24),
                    FontId::proportional(12.0),
                    ui.visuals().text_color(),
                );
                painter.text(
                    Pos2::new(inner.right(), inner.top() + 7.0),
                    Align2::RIGHT_CENTER,
                    &value_text,
                    FontId::monospace(11.0),
                    ui.visuals().weak_text_color(),
                );

                // Proportional Tufte bar (scaled honestly from 0 to top item).
                let bar_y = inner.bottom() - 5.0;
                let bar_track = Rect::from_min_max(
                    Pos2::new(inner.left(), bar_y - 3.0),
                    Pos2::new(inner.right(), bar_y + 2.0),
                );
                painter.rect_filled(bar_track, CornerRadius::same(2), track_fill);
                let ratio = (item.cost.max(0.0) / max_item_cost).clamp(0.0, 1.0) as f32;
                if ratio > 0.0 {
                    let fill_rect = Rect::from_min_size(
                        bar_track.min,
                        Vec2::new((bar_track.width() * ratio).max(2.0), bar_track.height()),
                    );
                    painter.rect_filled(fill_rect, CornerRadius::same(2), bar_accent);
                }

                let tooltip = if item.resource_group_id.is_some() {
                    format!(
                        "{} · {} ({:.1}%)\nClick to filter · Ctrl/Middle-click to open Resource group",
                        item.label,
                        format_currency(item.cost, &currency),
                        item.share * 100.0
                    )
                } else {
                    format!(
                        "{} · {} ({:.1}%)\nClick to filter Cost Analysis",
                        item.label,
                        format_currency(item.cost, &currency),
                        item.share * 100.0
                    )
                };
                let response = response.tooltip_above(tooltip);

                if let Some(rg_id) = &item.resource_group_id
                    && PortalTabOpen::opens_in_background(&response)
                {
                    open = Some(PortalTabOpen::Background(PortalTabTarget::ResourceGroup(
                        rg_id.clone(),
                    )));
                } else if response.clicked() {
                    clicked_label = Some(item.label.clone());
                }
            }

            if items.len() > visible_count {
                let remaining_count = items.len() - visible_count;
                let remaining_cost: f64 = items[visible_count..].iter().map(|i| i.cost).sum();
                ui.add_space(2.0);
                ui.weak(format!(
                    "+{remaining_count} more ({})",
                    format_currency(remaining_cost, &currency)
                ));
            }
        });

    if let Some(label) = clicked_label {
        let slot = match dimension {
            CostBreakdownDimension::ServiceName => &mut filter.service_name,
            CostBreakdownDimension::Location => &mut filter.location,
            CostBreakdownDimension::ResourceGroup => &mut filter.resource_group,
        };
        if slot
            .as_deref()
            .is_some_and(|existing| existing.eq_ignore_ascii_case(&label))
        {
            *slot = None;
        } else {
            *slot = Some(label);
        }
    }

    open
}

fn truncate_label(label: &str, max_chars: usize) -> String {
    let mut chars = label.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}
