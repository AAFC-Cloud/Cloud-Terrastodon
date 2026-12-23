use crate::app::MyApp;
use crate::portal_navigation_drag::PortalNavigationDrag;
use crate::portal_page::PortalPage;
use crate::portal_pane_id::PortalPaneId;
use crate::portal_pane_layout::PortalPaneLayout;
use crate::portal_split::PortalSplit;
use crate::portal_split_handle::show_split_junctions;
use crate::portal_split_side::PortalSplitSide;
use crate::portal_tab_drag::PortalTabDrag;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_window_id::PortalWindowId;
use crate::portal_window_pane_geometry::PortalWindowPaneGeometry;
use crate::scope_tags_browser::refresh_tagged_inventories;
use crate::status_bar_presentation::StatusBarPresentation;
use eframe::egui::Align;
use eframe::egui::Color32;
use eframe::egui::CursorIcon;
use eframe::egui::DragAndDrop;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Layout;
use eframe::egui::Margin;
use eframe::egui::PointerButton;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Ui;
use eframe::egui::UiBuilder;
use std::sync::Arc;
use std::time::Instant;

impl MyApp {
    pub(crate) fn show_portal_workspace(
        &mut self,
        ui: &mut Ui,
        window_id: PortalWindowId,
        activity_now: Instant,
    ) {
        let bounds = ui.available_rect_before_wrap();
        ui.set_min_size(bounds.size());
        if let Some(window) = self.tabs.window_mut(window_id) {
            window.pane_geometries.clear();
        }
        let layout = self.tabs.window_layout(window_id).clone();
        self.show_workspace_node(ui, window_id, &layout, bounds, activity_now);
        let mut handles = Vec::new();
        self.tabs
            .window_layout(window_id)
            .split_handles(bounds, &mut handles);
        show_split_junctions(ui, &handles, |marker, bounds, center| {
            self.tabs.resize_split(marker, bounds, center);
        });
        if let Some(drag) = &self.cross_window_drag
            && let Some(target) = drag.hovered_target
            && target.window == window_id
            && let Some(pane_bounds) = drag.hovered_pane_bounds
        {
            paint_workspace_drop_preview(ui, pane_bounds, target.side, target.join);
        }
    }

    fn show_workspace_node(
        &mut self,
        ui: &mut Ui,
        window_id: PortalWindowId,
        layout: &PortalPaneLayout,
        bounds: Rect,
        activity_now: Instant,
    ) {
        if !bounds.is_positive() {
            return;
        }
        match layout {
            PortalPaneLayout::Pane(id) => {
                self.show_workspace_pane(ui, window_id, *id, bounds, activity_now)
            }
            PortalPaneLayout::Split {
                marker,
                divider,
                children,
            } => {
                let mut division = *divider;
                let (_, handle, _) = division.layout(bounds);
                let response = ui
                    .interact(
                        handle,
                        ui.id().with(("split-divider", marker)),
                        Sense::drag(),
                    )
                    .on_hover_and_drag_cursor(if division.horizontal() {
                        CursorIcon::ResizeHorizontal
                    } else {
                        CursorIcon::ResizeVertical
                    });
                if response.dragged()
                    && let Some(pointer) = response.interact_pointer_pos()
                {
                    self.tabs.resize_split(*marker, bounds, pointer);
                    division.resize(bounds, pointer);
                }
                let (first, handle, second) = division.layout(bounds);
                ui.painter().rect_filled(
                    handle,
                    0.0,
                    if response.hovered() || response.dragged() {
                        Color32::from_rgb(0, 120, 212)
                    } else {
                        Color32::from_gray(224)
                    },
                );
                self.show_workspace_node(ui, window_id, &children[0], first, activity_now);
                self.show_workspace_node(ui, window_id, &children[1], second, activity_now);
            }
        }
    }

    fn show_workspace_pane(
        &mut self,
        ui: &mut Ui,
        window_id: PortalWindowId,
        id: PortalPaneId,
        bounds: Rect,
        activity_now: Instant,
    ) {
        let Some(initial_tab) = self.tabs.pane_active(id) else {
            return;
        };
        let mut pane = ui.new_child(
            UiBuilder::new()
                .id_salt(("portal-pane", id))
                .max_rect(bounds)
                .layout(Layout::top_down(Align::Min)),
        );
        pane.shrink_clip_rect(bounds);
        self.handle_pane_history_buttons(&pane, initial_tab);
        if self.tabs.navigation.toolbar_per_pane {
            self.pane_browser_toolbar(&mut pane, initial_tab);
        }
        self.portal_tabs_bar(&mut pane, id);
        let Some(tab) = self.tabs.pane_active(id) else {
            return;
        };
        let Some(target) = self.tabs.tab(tab).map(|tab| tab.target().clone()) else {
            return;
        };
        let pressed = pane.input(|input| {
            input.pointer.any_pressed() && !input.pointer.button_pressed(PointerButton::Middle)
        });
        if pressed
            && self.tabs.active_id() != tab
            && pane.rect_contains_pointer(pane.available_rect_before_wrap())
            && let Some(index) = self.tabs.index_of(tab)
        {
            self.tabs.select(index);
            pane.ctx().request_repaint();
        }

        let previous = self.tabs.active_id();
        self.tabs.set_active_for_render(tab);
        self.sync_azure_content();
        self.azure
            .resource_inventories
            .retain(|&pane, _| pane == id);
        refresh_tagged_inventories(self);
        pane.ctx().data_mut(|data| {
            data.insert_temp(PortalNavigationDrag::rendering_tab_id(), tab);
        });
        if self.tabs.navigation.main_per_pane {
            self.portal_navigation(&mut pane);
        }
        if self.tabs.navigation.status_bar == StatusBarPresentation::Docked
            && self.tabs.navigation.status_bar_per_pane
        {
            self.show_status_bar(&mut pane, activity_now);
        }
        let content_bounds = pane.available_rect_before_wrap();
        if let Some(window) = self.tabs.window_mut(window_id) {
            window.pane_geometries.push(PortalWindowPaneGeometry {
                pane: id,
                bounds,
                content: content_bounds,
            });
        }
        // A navigation item can change the active tab while laying out the rail.
        if content_bounds.is_positive()
            && self.tabs.active_id() == tab
            && self.tabs.active() == &target
        {
            track_alt_tab_drag(&pane, tab, content_bounds);
            let margin = match &target {
                PortalTabTarget::Page(page)
                    if !matches!(page, PortalPage::Home | PortalPage::History)
                        && !page.is_entra()
                        && !page.is_about_section()
                        && !page.is_audit_section()
                        && !page.is_pim_section()
                        && !page.is_shell_section() =>
                {
                    Margin::symmetric(16, 12)
                }
                PortalTabTarget::ResourcesOfType(_) | PortalTabTarget::LocalPath(_) => {
                    Margin::symmetric(16, 12)
                }
                _ => Margin::ZERO,
            };
            let mut content = pane.new_child(
                UiBuilder::new()
                    .id_salt(("portal-tab-content", tab))
                    .max_rect(content_bounds)
                    .layout(Layout::top_down(Align::Min)),
            );
            content.shrink_clip_rect(content_bounds);
            Frame::NONE.inner_margin(margin).show(&mut content, |ui| {
                self.show_portal_tab(ui, target.clone());
            });
        }
        pane.ctx().data_mut(|data| {
            data.remove::<PortalTabId>(PortalNavigationDrag::rendering_tab_id());
        });
        // Rendering an inactive split must not switch the toolbar's content state.
        if self.tabs.active_id() == tab && self.tabs.active() == &target {
            self.tabs.set_active_for_render(previous);
        }
        self.sync_azure_content();
        self.show_workspace_drop_target(&pane, id, bounds, content_bounds);
    }

    /// Render with this pane's tab and account. Only the focused pane may
    /// consume address shortcuts. A click anywhere on the bar, including its
    /// text editor, transfers focus before the next frame.
    fn pane_browser_toolbar(&mut self, ui: &mut Ui, tab: PortalTabId) {
        let previous = self.tabs.active_id();
        self.tabs.set_active_for_render(tab);
        self.sync_azure_content();
        ui.data_mut(|data| data.insert_temp(PortalNavigationDrag::rendering_tab_id(), tab));
        let bar = self.portal_browser_toolbar(ui, previous == tab);
        ui.data_mut(|data| data.remove::<PortalTabId>(PortalNavigationDrag::rendering_tab_id()));
        if previous != tab && self.tabs.active_id() == tab {
            if ui.rect_contains_pointer(bar)
                && ui.input(|input| {
                    input.pointer.primary_pressed() || input.pointer.secondary_pressed()
                })
                && let Some(index) = self.tabs.index_of(tab)
            {
                self.tabs.select(index);
                ui.ctx().request_repaint();
            } else {
                self.tabs.set_active_for_render(previous);
            }
            self.sync_azure_content();
        }
    }

    fn show_workspace_drop_target(
        &mut self,
        ui: &Ui,
        destination: PortalPaneId,
        bounds: Rect,
        content: Rect,
    ) {
        let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) else {
            return;
        };
        if !content.contains(pointer) || !ui.rect_contains_pointer(content) {
            return;
        }
        if let Some(drag) = DragAndDrop::payload::<PortalTabDrag>(ui.ctx()) {
            let tabs = drag.tabs(&self.tabs);
            if tabs.is_empty() {
                return;
            }
            // Drop in the center to join an existing pane, or at an edge to split it.
            let join = self.tabs.is_split()
                && content.shrink2(content.size() * 0.22).contains(pointer)
                && tabs
                    .iter()
                    .any(|&id| self.tabs.tab(id).is_some_and(|tab| tab.pane != destination));
            let side = PortalSplitSide::nearest(content, pointer);
            paint_workspace_drop_preview(ui, bounds, side, join);
            if ui.input(|input| input.pointer.button_released(PointerButton::Primary)) {
                DragAndDrop::take_payload::<PortalTabDrag>(ui.ctx());
                if join {
                    self.tabs.move_tabs_to_pane(&tabs, destination);
                } else {
                    self.tabs.split_tabs(&tabs, destination, side);
                }
                self.sync_azure_content();
                ui.ctx().request_repaint();
            }
            return;
        }
        if let Some((drag, split)) =
            navigation_drop(ui, bounds, content, pointer, self.tabs.is_split())
        {
            let target = drag.open.target().clone();
            let configure = |app: &mut MyApp, tab| drag.seed_tab(app, tab);
            if let Some(side) = split {
                self.open_split_tab_with(target, destination, side, drag.source_tab, configure);
            } else {
                self.open_pane_tab_with(target, destination, drag.source_tab, configure);
            }
            ui.ctx().request_repaint();
        }
    }
}

/// Show the destination before accepting a primary release. A side creates a
/// split with the chosen navigation defaults. A center drop joins an existing pane.
fn navigation_drop(
    ui: &Ui,
    bounds: Rect,
    content: Rect,
    pointer: Pos2,
    split: bool,
) -> Option<(Arc<PortalNavigationDrag>, Option<PortalSplitSide>)> {
    let drag = DragAndDrop::payload::<PortalNavigationDrag>(ui.ctx())?;
    if drag.origin.contains(pointer) {
        return None;
    }
    let join = split && content.shrink2(content.size() * 0.22).contains(pointer);
    let side = PortalSplitSide::nearest(content, pointer);
    paint_workspace_drop_preview(ui, bounds, side, join);
    if ui.input(|input| input.pointer.button_released(PointerButton::Primary)) {
        let drag = DragAndDrop::take_payload::<PortalNavigationDrag>(ui.ctx())?;
        return Some((drag, (!join).then_some(side)));
    }
    None
}

pub(crate) fn paint_workspace_drop_preview(
    ui: &Ui,
    bounds: Rect,
    side: PortalSplitSide,
    join: bool,
) {
    let preview = if join {
        bounds
    } else {
        let (first, _, second) = PortalSplit::new(side).layout(bounds);
        match side {
            PortalSplitSide::Left | PortalSplitSide::Top => first,
            PortalSplitSide::Right | PortalSplitSide::Bottom => second,
        }
    };
    // Use the workspace painter so the split preview also covers the tab rail.
    ui.painter().rect_filled(
        preview,
        0.0,
        Color32::from_rgba_unmultiplied(0, 120, 212, 38),
    );
    ui.painter().rect_stroke(
        preview,
        0.0,
        Stroke::new(2.0, Color32::from_rgb(0, 120, 212)),
        StrokeKind::Inside,
    );
}

fn track_alt_tab_drag(pane: &Ui, tab: PortalTabId, content_bounds: Rect) {
    let alt_drag_key = Id::new("portal_alt_tab_drag");
    let (alt_only, primary_pressed, primary_down, pointer_pos) = pane.input(|input| {
        let mods = input.modifiers;
        (
            mods.alt && !mods.ctrl && !mods.command && !mods.shift,
            input.pointer.button_pressed(PointerButton::Primary),
            input.pointer.primary_down(),
            input.pointer.interact_pos(),
        )
    });
    if !primary_down {
        pane.ctx()
            .data_mut(|data| data.remove::<(PortalTabId, Pos2)>(alt_drag_key));
        return;
    }
    if alt_only
        && primary_pressed
        && pane.rect_contains_pointer(content_bounds)
        && !DragAndDrop::has_any_payload(pane.ctx())
        && let Some(pos) = pointer_pos
    {
        pane.ctx()
            .data_mut(|data| data.insert_temp(alt_drag_key, (tab, pos)));
        return;
    }
    if let Some((origin_tab, origin_pos)) = pane
        .ctx()
        .data(|data| data.get_temp::<(PortalTabId, Pos2)>(alt_drag_key))
        && origin_tab == tab
        && let Some(pos) = pointer_pos
        && (pos - origin_pos).length() >= 4.0
        && !DragAndDrop::has_any_payload(pane.ctx())
    {
        pane.ctx()
            .data_mut(|data| data.remove::<(PortalTabId, Pos2)>(alt_drag_key));
        pane.ctx().stop_dragging();
        DragAndDrop::set_payload(pane.ctx(), PortalTabDrag::Tab(tab));
        pane.ctx().set_cursor_icon(CursorIcon::Grabbing);
        pane.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::RawInput;
    use eframe::egui::Vec2;

    #[test]
    fn link_drag_previews_then_splits_joins_or_cancels_on_release() {
        use crate::portal_tab_open::PortalTabOpen;

        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(920.0, 570.0));
        for (split, release, expected) in [
            (
                false,
                Some(bounds.right_center() - Vec2::X * 5.),
                Some(Some(PortalSplitSide::Right)),
            ),
            (true, Some(bounds.center()), Some(None)),
            (false, None, None),
        ] {
            let ctx = Context::default();
            let draw = |events| {
                let mut source = Pos2::ZERO;
                let mut dropped = None;
                let mut result = ctx.run_ui(
                    RawInput {
                        events,
                        screen_rect: Some(bounds),
                        ..Default::default()
                    },
                    |ui| {
                        let link = ui.link("Rule history");
                        source = link.rect.center();
                        let open = PortalTabOpen::from_response(&link, || {
                            PortalTabTarget::RuleHistory(None)
                        });
                        assert!(open.is_none());
                        if let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) {
                            dropped = navigation_drop(ui, bounds, bounds, pointer, split);
                        }
                    },
                );
                result.textures_delta.clear();
                (source, dropped)
            };
            let (source, _) = draw(Vec::new());
            assert_ne!(source, Pos2::ZERO);
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            draw(vec![Event::PointerMoved(source), button(source, true)]);
            let (_, preview) = draw(vec![Event::PointerMoved(bounds.center())]);
            assert!(preview.is_none());
            assert!(DragAndDrop::has_payload_of_type::<PortalNavigationDrag>(
                &ctx
            ));
            let pos = release.unwrap_or(source);
            let (_, dropped) = draw(vec![Event::PointerMoved(pos), button(pos, false)]);
            assert_eq!(dropped.map(|(_, side)| side), expected);
            assert!(!DragAndDrop::has_any_payload(&ctx));
        }
    }

    #[test]
    fn alt_drag_in_pane_content_starts_tab_drag_payload() {
        let context = Context::default();
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0));
        let tab = PortalTabId(7);
        let run = |mut events: Vec<Event>, modifiers| {
            events.insert(0, Event::ModifiersChanged(modifiers));
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| {
                    track_alt_tab_drag(ui, tab, bounds);
                },
            );
            output.textures_delta.clear();
        };

        let origin = Pos2::new(100.0, 100.0);
        let moved = Pos2::new(140.0, 120.0);

        // Plain drag without Alt does not start a tab drag.
        run(
            vec![
                Event::PointerMoved(origin),
                Event::PointerButton {
                    pos: origin,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
            Modifiers::NONE,
        );
        run(vec![Event::PointerMoved(moved)], Modifiers::NONE);
        assert!(DragAndDrop::payload::<PortalTabDrag>(&context).is_none());
        run(
            vec![Event::PointerButton {
                pos: moved,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );

        // Alt + primary drag starts PortalTabDrag::Tab(tab).
        run(
            vec![
                Event::PointerMoved(origin),
                Event::PointerButton {
                    pos: origin,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::ALT,
                },
            ],
            Modifiers::ALT,
        );
        run(vec![Event::PointerMoved(moved)], Modifiers::ALT);
        assert_eq!(
            DragAndDrop::payload::<PortalTabDrag>(&context).as_deref(),
            Some(&PortalTabDrag::Tab(tab))
        );
    }
}
