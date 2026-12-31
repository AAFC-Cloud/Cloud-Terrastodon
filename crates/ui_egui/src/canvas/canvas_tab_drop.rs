use super::canvas_library::CanvasLibrary;
use super::canvas_painter::ACCENT;
use super::canvas_surface::CanvasSurface;
use super::canvas_worker::CanvasWorker;
use crate::app::MyApp;
use crate::portal_navigation_drag::PortalNavigationDrag;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_tabs::PortalTabs;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasCard;
use cloud_terrastodon_excalidraw::CanvasCardPresentation;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_ui_shell::portal_pane_id::PortalPaneId;
use cloud_terrastodon_ui_shell::portal_tab_drag::PortalTabDrag;
use cloud_terrastodon_ui_shell::portal_tab_id::PortalTabId;
use cloud_terrastodon_ui_shell::shell_navigation_drag::ShellNavigationDrag;
use eframe::egui::Align2;
use eframe::egui::Color32;
use eframe::egui::DragAndDrop;
use eframe::egui::FontId;
use eframe::egui::PointerButton;
use eframe::egui::Pos2;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Ui;
use eframe::egui::vec2;
use eyre::Result;
use eyre::eyre;

/// A preview has no actions. A release consumes the payload but never
/// removes, activates or reparents the original tabs.
struct CanvasTabDrop {
    id: CanvasId,
    actions: Vec<CanvasAction>,
}

impl CanvasTabDrop {
    fn claim(
        ui: &Ui,
        pane: PortalPaneId,
        pointer: Pos2,
        library: &CanvasLibrary,
        tabs: &PortalTabs,
        name: impl Fn(Option<PortalTabId>, &PortalTabTarget, Option<String>) -> Option<String>,
        address: impl Fn(PortalTabId) -> Option<String>,
    ) -> Result<Option<Self>> {
        let Some(CanvasSurface { id, area, .. }) = CanvasSurface::current(ui, pane) else {
            return Ok(None);
        };
        if !area.contains(pointer) {
            return Ok(None);
        }
        let payload =
            DragAndDrop::payload::<PortalTabDrag>(ui.ctx()).filter(|drag| drag.tab_id().is_some());
        // Keep unsupported links available to the normal pane split handler.
        let link = DragAndDrop::payload::<PortalNavigationDrag>(ui.ctx())
            .and_then(|drag| {
                super::canvas_resource_link::address(drag.open()?.target())
                    .map(|a| (drag.source_tab, a, Some(drag.title.clone())))
            })
            .or_else(|| {
                DragAndDrop::payload::<ShellNavigationDrag<PortalTabTarget>>(ui.ctx()).and_then(
                    |drag| {
                        super::canvas_resource_link::address(&drag.target)
                            .map(|a| (drag.source_tab, a, Some(drag.title.clone())))
                    },
                )
            });
        if payload.is_none() && link.is_none() {
            return Ok(None);
        }
        let Some(editor) = library.editors.get(&id) else {
            return Ok(None);
        };
        let dest = pointer - area.min;
        let mut view = editor.doc.viewport;
        view.size = [f64::from(area.width()), f64::from(area.height())];
        let center = view.world([f64::from(dest.x), f64::from(dest.y)]);
        let released = ui.input(|i| i.pointer.button_released(PointerButton::Primary));
        let blocked = editor.drop_blocker().or_else(|| {
            editor
                .busy
                .then_some("Wait for the pending edit before dropping a reference.")
        });
        let color = if blocked.is_some() {
            Color32::from_rgb(152, 73, 20)
        } else {
            ACCENT
        };
        let paint = ui.painter().with_clip_rect(area);
        paint.rect_stroke(area, 4, Stroke::new(2., color), StrokeKind::Inside);
        let message = paint.layout(
            blocked.unwrap_or("Drop a reference").to_owned(),
            FontId::proportional(13.),
            Color32::WHITE,
            (area.width() - 44.).max(1.),
        );
        let pill = Align2::CENTER_TOP.anchor_size(
            area.center_top() + vec2(0., 12.),
            message.size() + vec2(22., 16.),
        );
        paint.rect_filled(pill, 7, color);
        paint.galley(pill.min + vec2(11., 8.), message, Color32::WHITE);

        let mut actions = Vec::new();
        if released {
            // Claim a blocked drop too, so the shell cannot move or split the source.
            DragAndDrop::clear_payload(ui.ctx());
            if let Some(reason) = blocked {
                return Err(eyre!(reason));
            }
            let addresses = payload
                .into_iter()
                .flat_map(|drag| drag.tabs(tabs))
                .map(|tab| {
                    address(tab)
                        .map(|a| (Some(tab), a, None))
                        .ok_or_else(|| eyre!("Tab {} has no address to insert.", tab.0))
                });
            for (index, entry) in addresses.chain(link.map(Ok)).enumerate() {
                let (source, address, label) = entry?;
                let spacing = CanvasCard::RESOURCE_SIZE[1] + 16.;
                let at = [center[0], center[1] + index as f64 * spacing];
                let target = super::canvas_resource_link::target(&address);
                actions.push(CanvasAction::Reference {
                    at,
                    address: address.try_into()?,
                });
                // Snapshot the source name so the drawing works offline.
                if let Some(target @ PortalTabTarget::Subscription(id)) = target {
                    let subtitle = id.to_string();
                    let is_name = |s: &String| !s.trim().is_empty() && s != &subtitle;
                    let title = name(source, &target, label.filter(is_name))
                        .filter(is_name)
                        .unwrap_or_else(|| "Azure subscription".to_owned());
                    actions.push(CanvasAction::SetCard {
                        presentation: CanvasCardPresentation {
                            title,
                            subtitle,
                            icon: None,
                        },
                    });
                }
            }
        }
        Ok(Some(Self { id, actions }))
    }
}

/// A drag outside a live canvas is left to the shell's normal pane split logic.
pub(crate) fn tab_drop(app: &mut MyApp, ui: &Ui, pane: PortalPaneId, pointer: Pos2) -> bool {
    let drop = match CanvasTabDrop::claim(
        ui,
        pane,
        pointer,
        &app.canvases,
        &app.tabs,
        |tab, target, label| {
            (!app.egui_config.demo_mode)
                .then(|| label.unwrap_or_else(|| app.tab_rail_title_for(tab, target).into_owned()))
        },
        |tab| {
            app.tabs
                .tab(tab)
                .and_then(|t| super::canvas_resource_link::address(t.target()))
                .or_else(|| app.canvas_tab_address(ui, tab))
        },
    ) {
        Ok(None) => return false,
        Err(e) => {
            app.canvases.error = Some(format!("{e:#}"));
            return true;
        }
        Ok(Some(drop)) => drop,
    };
    if drop.actions.is_empty() {
        return true;
    }
    let worker = CanvasWorker::new(app, ui.ctx());
    if let Some(editor) = app.canvases.editors.get_mut(&drop.id) {
        editor.actions(&drop.actions);
        editor.finish(&worker);
    }
    ui.ctx().request_repaint();
    true
}

#[cfg(test)]
mod tests {
    use super::super::canvas_editor::CanvasEditor;
    use super::super::canvas_view::CanvasView;
    use super::*;
    use crate::portal_page::PortalPage;
    use crate::portal_tab_open::PortalTabOpen;
    use cloud_terrastodon_excalidraw::CanvasScene;
    use cloud_terrastodon_excalidraw::CanvasStore;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::pos2;

    #[test]
    fn subscription_drag_uses_inventory_name_without_a_loaded_catalogue() -> Result<()> {
        use crate::reflected_table::ReflectedTable;
        use crate::reflected_table_column::ReflectedTableColumn;
        use crate::resource_inventory_row::ResourceInventoryRow;
        use cloud_terrastodon_azure::Resource;
        use cloud_terrastodon_azure::ResourceType;
        use cloud_terrastodon_azure::ScopeImpl;
        use eframe::egui::Id;
        use eframe::egui::Shape;
        use std::collections::HashMap;

        let uuid = "00000000-0000-0000-0000-000000000001";
        let subscription = uuid.parse()?;
        let mut resource = Resource {
            id: ScopeImpl::Subscription(subscription),
            kind: ResourceType::MICROSOFT_DOT_RESOURCES_SLASH_SUBSCRIPTIONS,
            name: uuid.into(),
            location: None,
            tags: Default::default(),
            properties: Default::default(),
        };
        resource.properties.display_name = Some("Example engineering".into());
        let row = ResourceInventoryRow::new(&resource, Some(subscription), None, None);
        let columns = [ReflectedTableColumn::new("Name", "name")
            .with_link("id")
            .with_icon(ResourceInventoryRow::icon)];
        let table = ReflectedTable::new("subscriptions", &columns);
        let mut checked = HashMap::new();
        let dir = tempfile::tempdir()?;
        let mut library = CanvasLibrary::new(CanvasStore::new(dir.path().to_owned()));
        let snapshot = library
            .store
            .create("Destination".parse()?, None, CanvasScene::blank()?)?;
        let id = snapshot.summary.id;
        library.editors.insert(id, CanvasEditor::new(snapshot));
        let mut tabs = PortalTabs::default();
        tabs.open(CanvasView::Editor.target(id));
        let pane = tabs.active_pane();
        let ctx = Context::default();
        let area = Rect::from_min_size(pos2(520., 50.), vec2(420., 500.));
        let mut frame = |events| {
            let mut claimed = None;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 800.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.set_max_width(480.);
                    assert!(
                        table
                            .show(ui, [&row], |_| Id::new("row"), &mut checked)
                            .is_none()
                    );
                    CanvasSurface::remember(ui, pane, id, area);
                    if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                        claimed = CanvasTabDrop::claim(
                            ui,
                            pane,
                            pos,
                            &library,
                            &tabs,
                            |_, _, label| label,
                            |_| panic!("unexpected tab"),
                        )
                        .unwrap();
                    }
                },
            );
            output.textures_delta.clear();
            (output, claimed)
        };
        let start = frame(vec![])
            .0
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(t) if t.galley.text() == row.name => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap();
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![Event::PointerMoved(start), button(start, true)]);
        frame(vec![Event::PointerMoved(area.center())]);
        let drop = frame(vec![button(area.center(), false)]).1.unwrap();
        let [
            CanvasAction::Reference { address, .. },
            CanvasAction::SetCard { presentation },
        ] = drop.actions.as_slice()
        else {
            panic!("expected a subscription card");
        };
        assert_eq!(address.as_str(), format!("/subscriptions/{uuid}"));
        assert_eq!(presentation.title, "Example engineering");
        assert_eq!(presentation.subtitle, uuid);
        assert!(!DragAndDrop::has_any_payload(&ctx));
        Ok(())
    }

    #[test]
    fn live_surface_accepts_one_inert_reference_without_moving_the_tab() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut library = CanvasLibrary::new(CanvasStore::new(dir.path().to_owned()));
        let snapshot = library
            .store
            .create("Destination".parse()?, None, CanvasScene::blank()?)?;
        let id = snapshot.summary.id;
        let mut editor = CanvasEditor::new(snapshot);
        editor.doc.viewport.zoom = 2.;
        editor.doc.viewport.center = [8., 12.];
        // A second pane may be a different size than the saved viewport.
        editor.doc.viewport.size = [1240., 720.];
        library.editors.insert(id, editor);
        let mut tabs = PortalTabs::default();
        let target = CanvasView::Editor.target(id);
        tabs.open(target.clone());
        let source = PortalTabTarget::Page(PortalPage::Excalidraw);
        let tab = tabs.open_background(source.clone());
        let pane = tabs.active_pane();
        let ctx = Context::default();
        let area = Rect::from_min_size(pos2(100., 100.), vec2(800., 600.));
        let pos = area.center() + vec2(64., -40.);
        let address = "ct excalidraw list";
        let resolve = |t| (t == tab).then(|| address.to_owned());
        for pressed in [true, false] {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 800.))),
                events: vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                if pressed {
                    DragAndDrop::set_payload(&ctx, PortalTabDrag::Tab(tab));
                }
                // A stale rectangle from a previous frame must not claim the drop.
                assert!(
                    CanvasTabDrop::claim(
                        ui,
                        pane,
                        pos,
                        &library,
                        &tabs,
                        |_, _, label| label,
                        resolve
                    )
                    .unwrap()
                    .is_none()
                );
                CanvasSurface::remember(ui, pane, id, area);
                assert!(
                    CanvasTabDrop::claim(
                        ui,
                        pane,
                        Pos2::ZERO,
                        &library,
                        &tabs,
                        |_, _, label| label,
                        resolve
                    )
                    .unwrap()
                    .is_none()
                );
                let drop = CanvasTabDrop::claim(
                    ui,
                    pane,
                    pos,
                    &library,
                    &tabs,
                    |_, _, label| label,
                    resolve,
                )
                .unwrap()
                .unwrap();
                assert_eq!(drop.id, id);
                assert_eq!(drop.actions.len(), usize::from(!pressed));
                assert_eq!(
                    DragAndDrop::has_payload_of_type::<PortalTabDrag>(&ctx),
                    pressed
                );
                if !pressed {
                    library.editors.get_mut(&id).unwrap().actions(&drop.actions);
                }
            });
            output.textures_delta.clear();
        }
        let item = library.editors[&id].doc.selected().unwrap();
        assert_eq!(item.resource_address(), Some(address));
        assert!(item.can_edit_reference());
        assert!(item.card.as_ref().unwrap().badge.is_some());
        assert_eq!([item.bounds.x, item.bounds.y], [40., -8.]);
        assert_eq!(tabs.tab(tab).unwrap().target(), &source);
        assert_eq!(tabs.active(), &target);
        assert_eq!(tabs.active_pane(), pane);
        let group =
            "/subscriptions/00000000-0000-0000-0000-000000000001/resourceGroups/synthetic-rg";
        let resource = super::super::canvas_resource_link::target(group).unwrap();
        let mut frame = |events| {
            let mut start = Pos2::ZERO;
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let link = ui.link("synthetic-rg");
                    start = link.rect.center();
                    assert!(
                        PortalTabOpen::from_navigation_response(&link, || resource.clone())
                            .is_none()
                    );
                    CanvasSurface::remember(ui, pane, id, area);
                    if let Some(point) = ui.input(|i| i.pointer.interact_pos())
                        && let Some(drop) = CanvasTabDrop::claim(
                            ui,
                            pane,
                            point,
                            &library,
                            &tabs,
                            |_, _, label| label,
                            |_| panic!("unexpected tab"),
                        )
                        .unwrap()
                        && !drop.actions.is_empty()
                    {
                        library.editors.get_mut(&id).unwrap().actions(&drop.actions);
                    }
                },
            );
            output.textures_delta.clear();
            start
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let start = frame(vec![]);
        frame(vec![Event::PointerMoved(start), button(start, true)]);
        frame(vec![Event::PointerMoved(pos)]);
        frame(vec![button(pos, false)]);
        assert!(!DragAndDrop::has_any_payload(&ctx));
        assert_eq!(
            library.editors[&id]
                .doc
                .selected()
                .unwrap()
                .resource_address(),
            Some(group)
        );
        assert_eq!(tabs.active(), &target);
        let subscription = "/subscriptions/00000000-0000-0000-0000-000000000001";
        for pressed in [true, false] {
            let mut frame = ctx.run_ui(
                RawInput {
                    events: vec![Event::PointerMoved(pos), button(pos, pressed)],
                    ..Default::default()
                },
                |ui| {
                    if pressed {
                        DragAndDrop::set_payload(&ctx, PortalTabDrag::Tab(tab));
                    }
                    CanvasSurface::remember(ui, pane, id, area);
                    let drop = CanvasTabDrop::claim(
                        ui,
                        pane,
                        pos,
                        &library,
                        &tabs,
                        |source, _, _| {
                            assert_eq!(source, Some(tab));
                            Some("Test subscription".into())
                        },
                        |_| Some(subscription.into()),
                    )
                    .unwrap()
                    .unwrap();
                    if !pressed {
                        let [
                            CanvasAction::Reference { address, .. },
                            CanvasAction::SetCard { presentation },
                        ] = drop.actions.as_slice()
                        else {
                            panic!("expected a named subscription card");
                        };
                        assert_eq!(address.as_str(), subscription);
                        assert_eq!(presentation.title, "Test subscription");
                        assert_eq!(
                            presentation.subtitle,
                            "00000000-0000-0000-0000-000000000001"
                        );
                    }
                },
            );
            frame.textures_delta.clear();
        }
        // A rejected drop is still consumed. The portal must not turn it
        // into a move, and the address resolver must never be invoked.
        library.editors.get_mut(&id).unwrap().conflict = Some("Concurrent edit".into());
        for pressed in [true, false] {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 800.))),
                events: vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                if pressed {
                    DragAndDrop::set_payload(&ctx, PortalTabDrag::Tab(tab));
                }
                CanvasSurface::remember(ui, pane, id, area);
                let claim = CanvasTabDrop::claim(
                    ui,
                    pane,
                    pos,
                    &library,
                    &tabs,
                    |_, _, label| label,
                    |_| panic!("blocked drops must not resolve addresses"),
                );
                if pressed {
                    assert!(claim.unwrap().unwrap().actions.is_empty());
                } else {
                    assert!(claim.err().unwrap().to_string().contains("save conflict"));
                }
                assert_eq!(
                    DragAndDrop::has_payload_of_type::<PortalTabDrag>(&ctx),
                    pressed
                );
            });
            output.textures_delta.clear();
        }
        assert_eq!(library.editors[&id].doc.drawing().elements.len(), 2);
        assert_eq!(tabs.tab(tab).unwrap().target(), &source);
        Ok(())
    }
}
