use crate::portal_navigation_drag::PortalNavigationDrag;
use crate::portal_split_side::PortalSplitSide;
use cloud_terrastodon_ui_shell::shell_workspace::paint_workspace_drop_preview;
use eframe::egui::DragAndDrop;
use eframe::egui::PointerButton;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Ui;
use std::sync::Arc;

/// Show the destination before accepting a primary release of a domain-specific
/// [`PortalNavigationDrag`]. A side creates a split with the chosen navigation
/// defaults; a center drop joins an existing pane.
pub(crate) fn navigation_drop(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_tab_target::PortalTabTarget;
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
}
