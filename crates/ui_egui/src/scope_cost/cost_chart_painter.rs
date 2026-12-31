use crate::response_tooltip::ResponseTooltip;
use crate::scope_cost::cost_daily_point::CostDailyPoint;
use crate::scope_cost::cost_forecast_summary::CostForecastSummary;
use crate::scope_cost::cost_formatting::format_compact_currency;
use crate::scope_cost::cost_formatting::format_currency;
use crate::scope_cost::cost_formatting::format_short_date;
use crate::scope_cost::cost_formatting::nice_y_ticks;
use crate::scope_cost::cost_granularity_option::CostGranularityOption;
use crate::scope_cost::cost_stacked_series::CostStackedSeries;
use crate::ui_theme_colors::UiThemeColors;
use eframe::egui::Align2;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::CornerRadius;
use eframe::egui::CursorIcon;
use eframe::egui::FontId;
use eframe::egui::Painter;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::Sense;
use eframe::egui::Shape;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eframe::egui::Vec2;

const CHART_HEIGHT: f32 = 250.0;

/// Restrained qualitative palette for stacked bars (colorblind-conscious, light & dark tuned).
fn series_color(index: usize, is_others: bool, dark_mode: bool) -> Color32 {
    if is_others {
        return if dark_mode {
            Color32::from_rgb(120, 128, 138)
        } else {
            Color32::from_rgb(154, 160, 166)
        };
    }
    const LIGHT: [Color32; 8] = [
        Color32::from_rgb(0, 120, 212),  // Azure blue
        Color32::from_rgb(0, 130, 114),  // Deep teal
        Color32::from_rgb(193, 108, 0),  // Ochre amber
        Color32::from_rgb(92, 87, 166),  // Slate indigo
        Color32::from_rgb(196, 77, 52),  // Coral rust
        Color32::from_rgb(79, 130, 54),  // Olive sage
        Color32::from_rgb(27, 127, 158), // Steel cyan
        Color32::from_rgb(143, 68, 120), // Muted plum
    ];
    const DARK: [Color32; 8] = [
        Color32::from_rgb(75, 168, 240),  // Sky blue
        Color32::from_rgb(54, 197, 179),  // Bright teal
        Color32::from_rgb(240, 170, 72),  // Warm amber
        Color32::from_rgb(145, 140, 230), // Periwinkle
        Color32::from_rgb(232, 122, 100), // Warm coral
        Color32::from_rgb(126, 194, 98),  // Fresh sage
        Color32::from_rgb(91, 192, 222),  // Ice cyan
        Color32::from_rgb(201, 123, 176), // Soft mauve
    ];
    let palette = if dark_mode { &DARK } else { &LIGHT };
    palette[index % palette.len()]
}

fn actual_accent(dark_mode: bool) -> Color32 {
    if dark_mode {
        Color32::from_rgb(46, 196, 182)
    } else {
        Color32::from_rgb(0, 130, 114)
    }
}

fn forecast_accent(dark_mode: bool) -> Color32 {
    if dark_mode {
        Color32::from_rgb(104, 184, 244)
    } else {
        Color32::from_rgb(0, 120, 212)
    }
}

fn budget_accent(dark_mode: bool) -> Color32 {
    if dark_mode {
        Color32::from_rgb(240, 106, 106)
    } else {
        Color32::from_rgb(197, 15, 31)
    }
}

fn grid_hairline_color(dark_mode: bool) -> Color32 {
    if dark_mode {
        Color32::from_rgba_unmultiplied(255, 255, 255, 24)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 20)
    }
}

fn baseline_axis_color(dark_mode: bool) -> Color32 {
    if dark_mode {
        Color32::from_gray(96)
    } else {
        Color32::from_gray(168)
    }
}

/// Paint the Tufte-refined Area chart (Accumulated or Daily) with optional Budget
/// reference line and dashed Forecast continuation curve.
pub(crate) fn paint_area_cost_chart(
    ui: &mut Ui,
    summary: &CostForecastSummary,
    granularity: CostGranularityOption,
    budget_reference: Option<(&str, f64)>,
) {
    if summary.actual_points.is_empty() && summary.forecast_points.is_empty() {
        ui.weak("No cost data returned for this timeframe.");
        return;
    }

    if granularity == CostGranularityOption::None {
        paint_total_comparison_chart(ui, summary, budget_reference);
        return;
    }

    let dark = ui.visuals().dark_mode;
    let is_accumulated = granularity == CostGranularityOption::Accumulated;
    let show_budget = is_accumulated
        && budget_reference.is_some_and(|(_, amount)| amount.is_finite() && amount > 0.0);
    let active_budget = show_budget.then_some(budget_reference).flatten();

    let all_points: Vec<&CostDailyPoint> = summary
        .actual_points
        .iter()
        .chain(summary.forecast_points.iter())
        .collect();
    if all_points.is_empty() {
        return;
    }

    let value_of = |point: &CostDailyPoint| -> f64 {
        if is_accumulated {
            point.cumulative_cost
        } else {
            point.daily_cost
        }
    };

    let mut max_y = 0.0_f64;
    for point in &all_points {
        max_y = max_y.max(value_of(point));
        if let Some(upper) = point.confidence_upper {
            max_y = max_y.max(upper);
        }
    }
    if let Some((_, budget_amount)) = active_budget {
        max_y = max_y.max(budget_amount);
    }

    let y_ticks = nice_y_ticks(max_y * 1.06, 4);
    let y_top = y_ticks.last().copied().unwrap_or(1.0).max(1e-6);

    let has_right_labels = active_budget.is_some() || !summary.forecast_points.is_empty();
    let left_margin = 72.0_f32;
    let right_margin = if has_right_labels {
        112.0_f32
    } else {
        18.0_f32
    };
    let top_margin = 14.0_f32;
    let bottom_margin = 28.0_f32;

    let width = ui.available_width().max(260.0);
    let (outer_rect, response) =
        ui.allocate_exact_size(Vec2::new(width, CHART_HEIGHT), Sense::hover());
    let plot_rect = Rect::from_min_max(
        Pos2::new(
            outer_rect.left() + left_margin,
            outer_rect.top() + top_margin,
        ),
        Pos2::new(
            (outer_rect.right() - right_margin).max(outer_rect.left() + left_margin + 80.0),
            outer_rect.bottom() - bottom_margin,
        ),
    );

    let painter = ui.painter().with_clip_rect(outer_rect);
    let text_color = ui.visuals().weak_text_color();
    let axis_font = FontId::proportional(11.0);
    let grid_stroke = Stroke::new(1.0, grid_hairline_color(dark));
    let baseline_stroke = Stroke::new(1.0, baseline_axis_color(dark));

    let y_for = |value: f64| -> f32 {
        let ratio = (value / y_top).clamp(0.0, 1.0) as f32;
        plot_rect.bottom() - ratio * plot_rect.height()
    };
    let total_points = all_points.len();
    let x_for = |index: usize| -> f32 {
        if total_points <= 1 {
            plot_rect.center().x
        } else {
            let t = (index as f32) / ((total_points - 1) as f32);
            plot_rect.left() + t * plot_rect.width()
        }
    };

    // Minimal horizontal reference gridlines + left-margin ticks (zero baseline).
    for (tick_index, &tick_value) in y_ticks.iter().enumerate() {
        let y = y_for(tick_value);
        let stroke = if tick_index == 0 {
            baseline_stroke
        } else {
            grid_stroke
        };
        painter.hline(plot_rect.x_range(), y, stroke);
        let label = format_compact_currency(tick_value, &summary.currency);
        painter.text(
            Pos2::new(plot_rect.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            label,
            axis_font.clone(),
            text_color,
        );
    }

    // Non-overlapping X-axis date ticks.
    let max_x_labels = ((plot_rect.width() / 68.0).floor() as usize).max(2);
    let stride = total_points.div_ceil(max_x_labels).max(1);
    let mut last_drawn_right = f32::NEG_INFINITY;
    for (index, point) in all_points.iter().enumerate() {
        let is_selected = index % stride == 0 || index + 1 == total_points;
        if !is_selected {
            continue;
        }
        let x = x_for(index);
        let label = format_short_date(&point.date);
        let estimated_half = (label.len() as f32) * 3.3 + 4.0;
        if x - estimated_half < last_drawn_right + 6.0 {
            continue;
        }
        painter.vline(
            x,
            plot_rect.bottom()..=(plot_rect.bottom() + 4.0),
            baseline_stroke,
        );
        painter.text(
            Pos2::new(x, plot_rect.bottom() + 14.0),
            Align2::CENTER_CENTER,
            label,
            axis_font.clone(),
            text_color,
        );
        last_drawn_right = x + estimated_half;
    }

    let actual_color = actual_accent(dark);
    let actual_fill = Color32::from_rgba_unmultiplied(
        actual_color.r(),
        actual_color.g(),
        actual_color.b(),
        if dark { 48 } else { 38 },
    );
    let y_zero = y_for(0.0);

    // Paint actual area using guaranteed-convex per-segment trapezoids.
    let actual_coords: Vec<Pos2> = summary
        .actual_points
        .iter()
        .enumerate()
        .map(|(index, point)| Pos2::new(x_for(index), y_for(value_of(point))))
        .collect();

    if actual_coords.len() >= 2 {
        for pair in actual_coords.windows(2) {
            let p0 = pair[0];
            let p1 = pair[1];
            painter.add(Shape::convex_polygon(
                vec![Pos2::new(p0.x, y_zero), p0, p1, Pos2::new(p1.x, y_zero)],
                actual_fill,
                Stroke::NONE,
            ));
        }
        painter.add(Shape::line(
            actual_coords.clone(),
            Stroke::new(2.0, actual_color),
        ));
    } else if let Some(&single) = actual_coords.first() {
        painter.line_segment(
            [Pos2::new(single.x, y_zero), single],
            Stroke::new(3.0, actual_color),
        );
    }

    if actual_coords.len() <= 35 {
        for &coord in &actual_coords {
            painter.circle_filled(coord, 2.5, actual_color);
        }
    }

    // Paint dashed forecast continuation curve + optional confidence band.
    let forecast_color = forecast_accent(dark);
    let actual_count = summary.actual_points.len();
    let mut forecast_end_y = None;
    if !summary.forecast_points.is_empty() {
        let mut forecast_coords = Vec::with_capacity(summary.forecast_points.len() + 1);
        if let Some(&last_actual) = actual_coords.last() {
            forecast_coords.push(last_actual);
        }
        for (offset, point) in summary.forecast_points.iter().enumerate() {
            let pos = Pos2::new(x_for(actual_count + offset), y_for(value_of(point)));
            forecast_coords.push(pos);
        }

        // Subtle confidence band when both bounds exist on consecutive points.
        let band_fill = Color32::from_rgba_unmultiplied(
            forecast_color.r(),
            forecast_color.g(),
            forecast_color.b(),
            if dark { 26 } else { 22 },
        );
        for offset in 0..summary.forecast_points.len().saturating_sub(1) {
            let a = &summary.forecast_points[offset];
            let b = &summary.forecast_points[offset + 1];
            if let (Some(a_lo), Some(a_hi), Some(b_lo), Some(b_hi)) = (
                a.confidence_lower,
                a.confidence_upper,
                b.confidence_lower,
                b.confidence_upper,
            ) {
                let x0 = x_for(actual_count + offset);
                let x1 = x_for(actual_count + offset + 1);
                painter.add(Shape::convex_polygon(
                    vec![
                        Pos2::new(x0, y_for(a_lo)),
                        Pos2::new(x0, y_for(a_hi)),
                        Pos2::new(x1, y_for(b_hi)),
                        Pos2::new(x1, y_for(b_lo)),
                    ],
                    band_fill,
                    Stroke::NONE,
                ));
            }
        }

        paint_dashed_polyline(
            &painter,
            &forecast_coords,
            Stroke::new(1.8, forecast_color),
            5.0,
            4.0,
        );
        if let Some(&end_pos) = forecast_coords.last() {
            painter.circle_filled(end_pos, 2.5, forecast_color);
            forecast_end_y = Some(end_pos.y);
        }
    }

    // Paint horizontal dashed Budget reference line + collision-free right-margin labels.
    let mut budget_label_y = None;
    if let Some((_, budget_amount)) = active_budget {
        let y = y_for(budget_amount);
        let budget_color = budget_accent(dark);
        paint_dashed_hline(
            &painter,
            plot_rect.left(),
            plot_rect.right(),
            y,
            Stroke::new(1.5, budget_color),
            6.0,
            4.0,
        );
        budget_label_y = Some((y, budget_amount, budget_color));
    }

    // Place right-margin direct labels with vertical de-collision so labels never overlap.
    let label_x = plot_rect.right() + 8.0;
    let mut placed_y: Option<f32> = None;
    if let Some((raw_y, budget_amount, color)) = budget_label_y {
        let y = raw_y.clamp(plot_rect.top() + 8.0, plot_rect.bottom() - 8.0);
        painter.text(
            Pos2::new(label_x, y),
            Align2::LEFT_CENTER,
            format!(
                "Budget {}",
                format_compact_currency(budget_amount, &summary.currency)
            ),
            axis_font.clone(),
            color,
        );
        placed_y = Some(y);
    }
    if let (Some(raw_y), Some(last_forecast)) = (forecast_end_y, summary.forecast_points.last()) {
        let mut y = raw_y.clamp(plot_rect.top() + 8.0, plot_rect.bottom() - 8.0);
        if let Some(prev_y) = placed_y
            && (y - prev_y).abs() < 16.0
        {
            y = if y >= prev_y {
                (prev_y + 16.0).min(plot_rect.bottom() - 6.0)
            } else {
                (prev_y - 16.0).max(plot_rect.top() + 6.0)
            };
        }
        painter.text(
            Pos2::new(label_x, y),
            Align2::LEFT_CENTER,
            format!(
                "Forecast {}",
                format_compact_currency(value_of(last_forecast), &summary.currency)
            ),
            axis_font,
            forecast_color,
        );
    }

    // Interactive hover crosshair & tooltip.
    if let Some(pointer) = response.hover_pos()
        && plot_rect.expand(6.0).contains(pointer)
    {
        let nearest = (0..total_points)
            .min_by(|&a, &b| {
                (x_for(a) - pointer.x)
                    .abs()
                    .total_cmp(&(x_for(b) - pointer.x).abs())
            })
            .unwrap_or(0);
        let point = all_points[nearest];
        let x = x_for(nearest);
        let y = y_for(value_of(point));
        let highlight_color = if point.is_forecast {
            forecast_color
        } else {
            actual_color
        };

        painter.vline(
            x,
            plot_rect.y_range(),
            Stroke::new(1.0, UiThemeColors::subtle_border_color(ui.visuals())),
        );
        painter.circle_filled(Pos2::new(x, y), 4.5, highlight_color);
        painter.circle_stroke(
            Pos2::new(x, y),
            5.5,
            Stroke::new(1.5, UiThemeColors::central_panel_fill(ui.visuals())),
        );

        response.on_hover_ui_at_pointer(|ui| {
            ui.strong(if point.is_forecast {
                format!("{} · Forecast", point.date)
            } else {
                point.date.clone()
            });
            ui.label(format!(
                "Daily: {}",
                format_currency(point.daily_cost, &summary.currency)
            ));
            if is_accumulated {
                ui.label(format!(
                    "Accumulated: {}",
                    format_currency(point.cumulative_cost, &summary.currency)
                ));
            }
            if let (Some(lo), Some(hi)) = (point.confidence_lower, point.confidence_upper) {
                ui.weak(format!(
                    "Confidence: {} – {}",
                    format_currency(lo, &summary.currency),
                    format_currency(hi, &summary.currency)
                ));
            }
            if let Some((budget_name, budget_amount)) = active_budget
                && budget_amount > 0.0
            {
                let pct = (point.cumulative_cost / budget_amount) * 100.0;
                ui.weak(format!("{pct:.1}% of {budget_name}"));
            }
        });
    }
}

/// Clean Tufte horizontal comparison bars when `Granularity = None` (single total period).
fn paint_total_comparison_chart(
    ui: &mut Ui,
    summary: &CostForecastSummary,
    budget_reference: Option<(&str, f64)>,
) {
    let dark = ui.visuals().dark_mode;
    let mut rows: Vec<(&str, f64, Color32)> = vec![(
        "Actual spend",
        summary.actual_total.max(0.0),
        actual_accent(dark),
    )];
    if let Some(forecast) = summary.total_forecast.filter(|v| v.is_finite()) {
        rows.push(("Forecast", forecast.max(0.0), forecast_accent(dark)));
    }
    let budget_amount = budget_reference
        .map(|(_, amount)| amount)
        .filter(|amount| amount.is_finite() && *amount > 0.0);
    let max_val = rows
        .iter()
        .map(|(_, val, _)| *val)
        .chain(budget_amount)
        .fold(0.0_f64, f64::max)
        .max(1e-6);

    let height = (rows.len() as f32) * 44.0 + 36.0;
    let width = ui.available_width().max(260.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);

    let label_col = 110.0_f32;
    let value_col = 104.0_f32;
    let bar_left = rect.left() + label_col;
    let bar_right = (rect.right() - value_col).max(bar_left + 80.0);
    let bar_span = bar_right - bar_left;
    let font = FontId::proportional(12.0);
    let text_color = ui.visuals().text_color();

    for (index, &(label, value, color)) in rows.iter().enumerate() {
        let cy = rect.top() + 26.0 + (index as f32) * 44.0;
        painter.text(
            Pos2::new(bar_left - 10.0, cy),
            Align2::RIGHT_CENTER,
            label,
            font.clone(),
            text_color,
        );
        let ratio = (value / max_val).clamp(0.0, 1.0) as f32;
        let bar_rect = Rect::from_min_size(
            Pos2::new(bar_left, cy - 10.0),
            Vec2::new((bar_span * ratio).max(2.0), 20.0),
        );
        painter.rect_filled(bar_rect, CornerRadius::same(2), color);
        painter.text(
            Pos2::new(bar_rect.right() + 8.0, cy),
            Align2::LEFT_CENTER,
            format_currency(value, &summary.currency),
            FontId::monospace(12.0),
            text_color,
        );
    }

    if let Some((budget_name, budget)) = budget_reference
        && budget.is_finite()
        && budget > 0.0
    {
        let bx = bar_left + bar_span * ((budget / max_val).clamp(0.0, 1.0) as f32);
        let bcolor = budget_accent(dark);
        let top = rect.top() + 8.0;
        let bottom = rect.bottom() - 18.0;
        paint_dashed_vline(
            &painter,
            bx,
            top,
            bottom,
            Stroke::new(1.5, bcolor),
            5.0,
            3.0,
        );
        painter.text(
            Pos2::new(bx, rect.bottom() - 7.0),
            Align2::CENTER_CENTER,
            format!(
                "{budget_name}: {}",
                format_compact_currency(budget, &summary.currency)
            ),
            FontId::proportional(11.0),
            bcolor,
        );
    }
}

/// Paint the Tufte-refined Stacked Column chart with top-N + `Others` series,
/// interactive hover day breakdown, and clickable legend entries to isolate a series.
///
/// Returns `Some(series_label)` when the user clicked a legend item to toggle isolation.
pub(crate) fn paint_stacked_bar_cost_chart(
    ui: &mut Ui,
    stacked: &CostStackedSeries,
    granularity: CostGranularityOption,
    selected_series: Option<&str>,
    budget_reference: Option<(&str, f64)>,
) -> Option<String> {
    if stacked.days.is_empty() || stacked.series.is_empty() {
        ui.weak("No cost data returned for this timeframe.");
        return None;
    }

    let dark = ui.visuals().dark_mode;
    let is_accumulated = granularity == CostGranularityOption::Accumulated;
    let active_budget = is_accumulated
        .then_some(budget_reference)
        .flatten()
        .filter(|(_, amount)| amount.is_finite() && *amount > 0.0);

    let mut max_y = 0.0_f64;
    for day in &stacked.days {
        let positive_sum: f64 = day
            .segments
            .iter()
            .copied()
            .filter(|value| *value > 0.0)
            .sum();
        max_y = max_y.max(positive_sum);
    }
    if let Some((_, budget_amount)) = active_budget {
        max_y = max_y.max(budget_amount);
    }

    let y_ticks = nice_y_ticks(max_y * 1.06, 4);
    let y_top = y_ticks.last().copied().unwrap_or(1.0).max(1e-6);

    let left_margin = 72.0_f32;
    let right_margin = if active_budget.is_some() { 104.0 } else { 18.0 };
    let top_margin = 14.0_f32;
    let bottom_margin = 28.0_f32;

    let width = ui.available_width().max(260.0);
    let (outer_rect, response) =
        ui.allocate_exact_size(Vec2::new(width, CHART_HEIGHT), Sense::hover());
    let plot_rect = Rect::from_min_max(
        Pos2::new(
            outer_rect.left() + left_margin,
            outer_rect.top() + top_margin,
        ),
        Pos2::new(
            (outer_rect.right() - right_margin).max(outer_rect.left() + left_margin + 80.0),
            outer_rect.bottom() - bottom_margin,
        ),
    );

    let painter = ui.painter().with_clip_rect(outer_rect);
    let text_color = ui.visuals().weak_text_color();
    let axis_font = FontId::proportional(11.0);
    let grid_stroke = Stroke::new(1.0, grid_hairline_color(dark));
    let baseline_stroke = Stroke::new(1.0, baseline_axis_color(dark));

    let y_for = |value: f64| -> f32 {
        let ratio = (value / y_top).clamp(0.0, 1.0) as f32;
        plot_rect.bottom() - ratio * plot_rect.height()
    };

    for (tick_index, &tick_value) in y_ticks.iter().enumerate() {
        let y = y_for(tick_value);
        let stroke = if tick_index == 0 {
            baseline_stroke
        } else {
            grid_stroke
        };
        painter.hline(plot_rect.x_range(), y, stroke);
        painter.text(
            Pos2::new(plot_rect.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            format_compact_currency(tick_value, &stacked.currency),
            axis_font.clone(),
            text_color,
        );
    }

    let day_count = stacked.days.len();
    let slot_width = plot_rect.width() / (day_count as f32);
    let bar_width = (slot_width * 0.72).clamp(3.0, 44.0);
    let slot_center_x =
        |index: usize| -> f32 { plot_rect.left() + ((index as f32) + 0.5) * slot_width };

    let hovered_day = response.hover_pos().and_then(|pos| {
        if !plot_rect.expand2(Vec2::new(4.0, 6.0)).contains(pos) {
            return None;
        }
        let raw = ((pos.x - plot_rect.left()) / slot_width).floor() as isize;
        let clamped = raw.clamp(0, (day_count as isize) - 1) as usize;
        Some(clamped)
    });

    if let Some(day_index) = hovered_day {
        let x0 = plot_rect.left() + (day_index as f32) * slot_width;
        let band = Rect::from_min_max(
            Pos2::new(x0, plot_rect.top()),
            Pos2::new(x0 + slot_width, plot_rect.bottom()),
        );
        let band_color = if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 16)
        } else {
            Color32::from_rgba_unmultiplied(0, 120, 212, 16)
        };
        painter.rect_filled(band, CornerRadius::ZERO, band_color);
    }

    // Paint stacked columns bottom-to-top from honest zero baseline.
    for (day_index, day) in stacked.days.iter().enumerate() {
        let cx = slot_center_x(day_index);
        let x_min = cx - bar_width * 0.5;
        let x_max = cx + bar_width * 0.5;
        let mut cursor = 0.0_f64;

        for (series_index, &segment) in day.segments.iter().enumerate() {
            if !segment.is_finite() || segment <= 0.0 {
                continue;
            }
            let y_bottom = y_for(cursor);
            cursor += segment;
            let y_top_seg = y_for(cursor);
            let seg_rect =
                Rect::from_min_max(Pos2::new(x_min, y_top_seg), Pos2::new(x_max, y_bottom));
            if seg_rect.height() < 0.5 {
                continue;
            }
            let info = &stacked.series[series_index];
            let mut color = series_color(series_index, info.is_others, dark);
            if let Some(selected) = selected_series
                && !info.label.eq_ignore_ascii_case(selected)
            {
                color = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 64);
            }
            painter.rect_filled(seg_rect, CornerRadius::ZERO, color);
        }
    }

    // Non-overlapping X-axis date ticks.
    let max_x_labels = ((plot_rect.width() / 68.0).floor() as usize).max(2);
    let stride = day_count.div_ceil(max_x_labels).max(1);
    let mut last_drawn_right = f32::NEG_INFINITY;
    for (index, day) in stacked.days.iter().enumerate() {
        let is_selected = index % stride == 0 || index + 1 == day_count;
        if !is_selected {
            continue;
        }
        let cx = slot_center_x(index);
        let label = format_short_date(&day.date);
        let estimated_half = (label.len() as f32) * 3.3 + 4.0;
        if cx - estimated_half < last_drawn_right + 6.0 {
            continue;
        }
        painter.vline(
            cx,
            plot_rect.bottom()..=(plot_rect.bottom() + 4.0),
            baseline_stroke,
        );
        painter.text(
            Pos2::new(cx, plot_rect.bottom() + 14.0),
            Align2::CENTER_CENTER,
            label,
            axis_font.clone(),
            text_color,
        );
        last_drawn_right = cx + estimated_half;
    }

    if let Some((_, budget_amount)) = active_budget {
        let y = y_for(budget_amount);
        let bcolor = budget_accent(dark);
        paint_dashed_hline(
            &painter,
            plot_rect.left(),
            plot_rect.right(),
            y,
            Stroke::new(1.5, bcolor),
            6.0,
            4.0,
        );
        painter.text(
            Pos2::new(plot_rect.right() + 8.0, y),
            Align2::LEFT_CENTER,
            format!(
                "Budget {}",
                format_compact_currency(budget_amount, &stacked.currency)
            ),
            axis_font,
            bcolor,
        );
    }

    // Hover breakdown tooltip for the hovered day column.
    if let Some(day_index) = hovered_day {
        let day = &stacked.days[day_index];
        response.on_hover_ui_at_pointer(|ui| {
            ui.strong(format!(
                "{} · {}",
                day.date,
                format_currency(day.total_cost, &stacked.currency)
            ));
            let mut entries: Vec<(usize, f64)> = day
                .segments
                .iter()
                .copied()
                .enumerate()
                .filter(|(_, value)| value.abs() > 1e-6)
                .collect();
            entries.sort_by(|(_, a), (_, b)| b.total_cmp(a));
            let denom = if day.total_cost.abs() > 1e-6 {
                day.total_cost.abs()
            } else {
                1.0
            };
            for (series_index, value) in entries {
                let info = &stacked.series[series_index];
                let swatch = series_color(series_index, info.is_others, dark);
                let pct = (value / denom) * 100.0;
                ui.horizontal(|ui| {
                    let (swatch_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    ui.painter()
                        .rect_filled(swatch_rect, CornerRadius::same(2), swatch);
                    ui.label(&info.label);
                    ui.monospace(format!(
                        "{} ({pct:.0}%)",
                        format_currency(value, &stacked.currency)
                    ));
                });
            }
        });
    }

    // Clickable legend strip directly below the stacked chart.
    ui.add_space(6.0);
    let mut toggled = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
        for (index, item) in stacked.series.iter().enumerate() {
            let active =
                selected_series.is_some_and(|selected| item.label.eq_ignore_ascii_case(selected));
            let swatch = series_color(index, item.is_others, dark);
            let label = format!(
                "{}  {}",
                item.label,
                format_compact_currency(item.total_cost, &stacked.currency)
            );
            let fill = if active {
                UiThemeColors::nav_item_fill(ui.visuals(), true)
            } else {
                Color32::TRANSPARENT
            };
            let stroke = if active {
                Stroke::new(1.0, swatch)
            } else {
                Stroke::new(1.0, UiThemeColors::subtle_border_color(ui.visuals()))
            };
            let button = ui
                .horizontal(|ui| {
                    let (swatch_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    ui.painter()
                        .rect_filled(swatch_rect, CornerRadius::same(2), swatch);
                    let response = ui
                        .add(
                            Button::new(RichText::new(label).small())
                                .fill(fill)
                                .stroke(stroke)
                                .corner_radius(CornerRadius::same(4)),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .tooltip_above(if active {
                            "Click to clear series highlight"
                        } else {
                            "Click to highlight this series"
                        });
                    response.clicked()
                })
                .inner;
            if button {
                toggled = Some(item.label.clone());
            }
        }
    });

    toggled
}

fn paint_dashed_hline(
    painter: &Painter,
    x0: f32,
    x1: f32,
    y: f32,
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
    let mut x = x0;
    let step = (dash + gap).max(1.0);
    while x < x1 {
        let end = (x + dash).min(x1);
        painter.line_segment([Pos2::new(x, y), Pos2::new(end, y)], stroke);
        x += step;
    }
}

fn paint_dashed_vline(
    painter: &Painter,
    x: f32,
    y0: f32,
    y1: f32,
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
    let mut y = y0;
    let step = (dash + gap).max(1.0);
    while y < y1 {
        let end = (y + dash).min(y1);
        painter.line_segment([Pos2::new(x, y), Pos2::new(x, end)], stroke);
        y += step;
    }
}

fn paint_dashed_polyline(painter: &Painter, points: &[Pos2], stroke: Stroke, dash: f32, gap: f32) {
    let step = (dash + gap).max(1.0);
    for pair in points.windows(2) {
        let start = pair[0];
        let end = pair[1];
        let delta = end - start;
        let len = delta.length();
        if len <= 0.01 {
            continue;
        }
        let dir = delta / len;
        let mut dist = 0.0_f32;
        while dist < len {
            let seg_end = (dist + dash).min(len);
            painter.line_segment([start + dir * dist, start + dir * seg_end], stroke);
            dist += step;
        }
    }
}
