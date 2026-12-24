use crate::portal_route::PortalRoute;
use crate::portal_split::PortalSplit;
use crate::portal_split_side::PortalSplitSide;
use crate::portal_tab_drag::PortalTabDrag;
use crate::portal_tab_id::PortalTabId;
use crate::shell_navigation_drag::ShellNavigationDrag;
use eframe::egui::Color32;
use eframe::egui::CursorIcon;
use eframe::egui::DragAndDrop;
use eframe::egui::Id;
use eframe::egui::PointerButton;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Ui;
use std::sync::Arc;

/// Paint the live split-or-join drop preview rectangle over a workspace pane.
pub fn paint_workspace_drop_preview(ui: &Ui, bounds: Rect, side: PortalSplitSide, join: bool) {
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

/// Start dragging `tab` when the user holds Alt and drags across the pane's content area.
pub fn track_alt_tab_drag(pane: &Ui, tab: PortalTabId, content_bounds: Rect) {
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

/// Show a drop preview for a generic [`ShellNavigationDrag`] and return the payload
/// plus optional split side (`None` means join existing pane) on primary release.
pub fn navigation_drop<R: PortalRoute + Send + Sync>(
    ui: &Ui,
    bounds: Rect,
    content: Rect,
    pointer: Pos2,
    split: bool,
) -> Option<(Arc<ShellNavigationDrag<R>>, Option<PortalSplitSide>)> {
    let drag = DragAndDrop::payload::<ShellNavigationDrag<R>>(ui.ctx())?;
    if drag.origin.contains(pointer) {
        return None;
    }
    let join = split && content.shrink2(content.size() * 0.22).contains(pointer);
    let side = PortalSplitSide::nearest(content, pointer);
    paint_workspace_drop_preview(ui, bounds, side, join);
    if ui.input(|input| input.pointer.button_released(PointerButton::Primary)) {
        let drag = DragAndDrop::take_payload::<ShellNavigationDrag<R>>(ui.ctx())?;
        return Some((drag, (!join).then_some(side)));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell_tab_open::ShellTabOpen;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::RawInput;
    use eframe::egui::Vec2;

    #[derive(Clone, Debug, Eq, PartialEq)]
    enum TestRoute {
        Home,
        Reviews,
    }

    impl PortalRoute for TestRoute {
        fn home() -> Self {
            Self::Home
        }
    }

    #[test]
    fn link_drag_previews_then_splits_joins_or_cancels_on_release() {
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(920.0, 570.0));
        for (split, release, expected) in [
            (
                false,
                Some(bounds.right_center() - Vec2::X * 5.0),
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
                        let link = ui.link("Reviews");
                        source = link.rect.center();
                        let open = ShellTabOpen::from_response(&link, || TestRoute::Reviews);
                        assert!(open.is_none());
                        if let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) {
                            dropped =
                                navigation_drop::<TestRoute>(ui, bounds, bounds, pointer, split);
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
            assert!(DragAndDrop::has_payload_of_type::<
                ShellNavigationDrag<TestRoute>,
            >(&ctx));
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
