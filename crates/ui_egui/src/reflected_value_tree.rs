use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_tree_expansion::ReflectedTreeExpansion;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use crate::rule_history_view::RuleHistoryView;
use cloud_terrastodon_azure::EntraDirectoryObject;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationExecutionResultDisclosureAuthorizationDecisionRequest;
use cloud_terrastodon_shell::RuleHistoryEntry;
use cloud_terrastodon_shell::ShellShapeType;
use eframe::egui::CollapsingHeader;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eframe::egui::WidgetText;
use facet::Def;
use facet_reflect::Peek;
use facet_reflect::PeekDynamicValue;
use facet_reflect::PeekStruct;
use std::borrow::Cow;

/// Draw reflected values as a tree, with optional navigation and expansion controls.
#[derive(Default)]
pub(crate) struct ReflectedValueTree<'a> {
    current: Option<&'a PortalTabTarget>,
    navigation: Option<PortalTabOpen>,
    expansion: Option<&'a mut ReflectedTreeExpansion>,
    level: usize,
    show_item_names: bool,
}

impl ReflectedValueTree<'_> {
    const PREVIEW_LIST_PAGE_SIZE: usize = 100;

    pub fn show(
        ui: &mut Ui,
        value: Peek<'_, 'static>,
        current: Option<&PortalTabTarget>,
    ) -> Option<PortalTabOpen> {
        let mut tree = ReflectedValueTree {
            current,
            ..Default::default()
        };
        tree.show_root(ui, value);
        tree.navigation
    }

    pub fn show_preview(
        ui: &mut Ui,
        value: Peek<'_, 'static>,
        scroll: ScrollArea,
        demo_mode: bool,
    ) -> Option<PortalTabOpen> {
        let id = ui.make_persistent_id("reflected-tree-expansion");
        let mut expansion: ReflectedTreeExpansion =
            ui.data_mut(|data| data.remove_temp(id)).unwrap_or_default();
        let levels = expansion.begin(ui);
        let mut navigation = None;
        scroll.show(ui, |ui| {
            if !ui.clip_rect().is_positive() {
                return;
            }
            let mut tree = ReflectedValueTree {
                expansion: Some(&mut expansion),
                show_item_names: !demo_mode,
                ..Default::default()
            };
            tree.show_root(ui, value);
            navigation = tree.navigation;
        });
        if expansion.levels() != levels {
            ui.ctx().request_repaint();
        }
        ui.data_mut(|data| data.insert_temp(id, expansion));
        navigation
    }

    fn show_root(&mut self, ui: &mut Ui, value: Peek<'_, 'static>) {
        let expand_lists = self.expansion.is_some();
        if expand_lists
            && let Ok(shapes) = value.get::<Vec<ShellShapeType>>()
            && let Some(root) = shapes.first()
        {
            self.show_shape_type(ui, &root.type_name, root, shapes, &mut Vec::new());
        } else if let Ok(dynamic) = value.into_dynamic_value() {
            self.show_dynamic(ui, dynamic, None, 0, expand_lists);
        } else if let Some(text) = ReflectedValue::scalar_proxy_text(value) {
            ui.label(text);
        } else if let Ok(record) = value.into_struct() {
            self.show_record(ui, value, record, 0);
        } else {
            self.show_field(ui, value, value.shape().effective_name(), 0, expand_lists);
        }
    }

    fn show_shape_type<'a>(
        &mut self,
        ui: &mut Ui,
        title: &str,
        shape: &'a ShellShapeType,
        types: &'a [ShellShapeType],
        ancestors: &mut Vec<&'a ShellShapeType>,
    ) {
        if shape.members.is_empty()
            || ancestors
                .iter()
                .any(|ancestor| std::ptr::eq(*ancestor, shape))
        {
            ui.label(title);
            return;
        }
        let root = ancestors.is_empty();
        self.show_header(ui, title, root, |tree, ui| {
            ancestors.push(shape);
            for (index, member) in shape.members.iter().enumerate() {
                ui.push_id(index, |ui| {
                    let title = format!("{} · {}", member.name, member.type_name);
                    if let Some(child) = member.described_type(types) {
                        tree.show_shape_type(ui, &title, child, types, ancestors);
                    } else {
                        ui.label(title);
                    }
                });
            }
            ancestors.pop();
        });
    }

    fn show_record(
        &mut self,
        ui: &mut Ui,
        owner: Peek<'_, 'static>,
        record: PeekStruct<'_, 'static>,
        depth: usize,
    ) {
        for (index, field) in record.ty().fields.iter().enumerate() {
            let label = field.effective_name().replace('_', " ");
            if field.is_sensitive() {
                ui.label(format!("{label} · Redacted"));
            } else if let Ok(value) = record.field(index) {
                let label = if self.expansion.as_ref().is_some_and(|e| e.show_types) {
                    format!("{label} · {}", value.shape().type_name())
                } else {
                    label
                };
                // Only the typed authorization records define these fields as registry identities.
                if self.show_item_names
                    && matches!(field.name, "argument_shapes" | "operation")
                    && (owner.get::<OperationAuthorizationDecisionRequest>().is_ok()
                        || owner
                            .get::<OperationExecutionResultDisclosureAuthorizationDecisionRequest>()
                            .is_ok()
                        || owner.get::<RuleHistoryEntry>().is_ok())
                {
                    if field.name == "argument_shapes"
                        && let Ok(names) = value.get::<Vec<String>>()
                    {
                        self.show_header(
                            ui,
                            format!("{label} ({})", names.len()),
                            false,
                            |tree, ui| {
                                for (i, name) in names.iter().enumerate() {
                                    ui.push_id(i, |ui| {
                                        tree.navigation = RuleHistoryView::type_link(ui, name)
                                            .or(tree.navigation.take());
                                    });
                                }
                            },
                        );
                        continue;
                    }
                    if field.name == "operation"
                        && let Ok(name) = value.get::<String>()
                    {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(&label);
                            self.navigation =
                                RuleHistoryView::type_link(ui, name).or(self.navigation.take());
                        });
                        continue;
                    }
                }
                self.show_field(ui, value, &label, depth, false);
            }
        }
    }

    fn show_field(
        &mut self,
        ui: &mut Ui,
        value: Peek<'_, 'static>,
        label: &str,
        depth: usize,
        expand_lists: bool,
    ) {
        if depth >= 8 {
            ui.label(format!("{label} · {}", value.shape().effective_name()));
            return;
        }
        if let Ok(dynamic) = value.into_dynamic_value() {
            self.show_dynamic(ui, dynamic, Some(label), depth, expand_lists);
            return;
        }
        if let Some(current) = self.current
            && let Some(target) = ReflectedValue::from_peek(value).navigation_target()
            && target != *current
        {
            ui.horizontal_wrapped(|ui| {
                ui.strong(label);
                let response = ui.link(target.title().as_ref());
                if let Some(open) = PortalTabOpen::from_response(&response, || target) {
                    self.navigation = Some(open);
                }
            });
        } else if let Ok(option) = value.into_option() {
            if let Some(value) = option.value() {
                self.show_field(ui, value, label, depth + 1, expand_lists);
            } else {
                ui.label(format!("{label} · —"));
            }
        } else if let Ok(map) = value.into_map() {
            if self.expansion.is_some() && map.is_empty() {
                ui.label(format!("{label} (0)"));
                return;
            }
            self.show_header(ui, format!("{label} ({})", map.len()), false, |tree, ui| {
                let mut entries: Vec<_> = map
                    .iter()
                    .enumerate()
                    .map(|(index, (key, value))| {
                        // A structured key can itself contain sensitive fields.
                        let label = if matches!(key.shape().def, Def::Scalar) {
                            key.to_string()
                        } else {
                            format!("Entry {}", index + 1)
                        };
                        (label, value)
                    })
                    .collect();
                entries.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
                for (index, (key, value)) in entries.into_iter().enumerate() {
                    ui.push_id(index, |ui| {
                        tree.show_field(ui, value, &key, depth + 1, false)
                    });
                }
            });
        } else if let Ok(list) = value.into_list_like() {
            self.show_list(ui, label, list.iter(), depth, expand_lists);
        } else if let Ok(pointer) = value.into_pointer()
            && let Some(inner) = pointer.borrow_inner()
        {
            self.show_field(ui, inner, label, depth + 1, expand_lists);
        } else if let Some(text) = ReflectedValue::scalar_proxy_text(value) {
            ui.horizontal_wrapped(|ui| {
                ui.strong(label);
                ui.label(text);
            });
        } else if let Ok(record) = value.into_struct() {
            if let [field] = record.ty().fields
                && !field.is_sensitive()
                && let Ok(value) = record.field(0)
            {
                self.show_field(ui, value, label, depth + 1, false);
            } else {
                self.show_header(ui, label, false, |tree, ui| {
                    tree.show_record(ui, value, record, depth + 1)
                });
            }
        } else if let Ok(enumeration) = value.into_enum()
            && let Ok(variant) = enumeration.active_variant()
        {
            let title = format!("{label} · {}", variant.name);
            if variant.data.fields.is_empty() {
                ui.label(title);
            } else {
                self.show_header(ui, title, false, |tree, ui| {
                    for (index, field) in variant.data.fields.iter().enumerate() {
                        let label = field.effective_name().replace('_', " ");
                        if field.is_sensitive() {
                            ui.label(format!("{label} · Redacted"));
                        } else if let Ok(Some(child)) = enumeration.field(index) {
                            tree.show_field(ui, child, &label, depth + 1, false);
                        }
                    }
                });
            }
        } else if value.shape().vtable.has_display() {
            ui.horizontal_wrapped(|ui| {
                ui.strong(label);
                ui.label(value.to_string());
            });
        } else {
            ui.label(format!("{label} · {}", value.shape().effective_name()));
        }
    }

    fn show_dynamic(
        &mut self,
        ui: &mut Ui,
        value: PeekDynamicValue<'_, 'static>,
        label: Option<&str>,
        depth: usize,
        expand_lists: bool,
    ) {
        if let Some(entries) = value.object_iter() {
            let count = entries.len();
            let show_entries = |tree: &mut Self, ui: &mut Ui| {
                for (key, child) in entries {
                    ui.push_id(key, |ui| tree.show_field(ui, child, key, depth + 1, false));
                }
            };
            if let Some(label) = label {
                if self.expansion.is_some() && count == 0 {
                    ui.label(format!("{label} (0)"));
                } else {
                    self.show_header(ui, format!("{label} ({count})"), false, show_entries);
                }
            } else if count == 0 {
                ui.label("Empty object");
            } else {
                show_entries(self, ui);
            }
        } else if let Some(items) = value.array_iter() {
            self.show_list(ui, label.unwrap_or("Items"), items, depth, expand_lists);
        } else {
            let text = value.as_str().map(Cow::Borrowed).unwrap_or_else(|| {
                Cow::Owned(
                    facet_json::peek_to_string(value.peek())
                        .unwrap_or_else(|_| format!("{:?}", value.kind())),
                )
            });
            if let Some(label) = label {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(label);
                    ui.label(text);
                });
            } else {
                ui.label(text);
            }
        }
    }

    fn show_list<'v>(
        &mut self,
        ui: &mut Ui,
        label: &str,
        items: impl ExactSizeIterator<Item = Peek<'v, 'static>>,
        depth: usize,
        expand_lists: bool,
    ) {
        let count = items.len();
        let title = format!("{label} ({count})");
        if self.expansion.is_some() && count == 0 {
            ui.label(title);
            return;
        }
        // Reserve the record inspection depth for the values at the end of the list chain.
        let child_depth = if expand_lists { 0 } else { depth + 1 };
        let preview_paged = self.expansion.is_some() && count > Self::PREVIEW_LIST_PAGE_SIZE;
        self.show_header(ui, title, expand_lists, |tree, ui| {
            let limit_id = ui.make_persistent_id(("reflected-list-limit", label));
            let visible_limit = if preview_paged {
                ui.data(|data| data.get_temp::<usize>(limit_id))
                    .unwrap_or(Self::PREVIEW_LIST_PAGE_SIZE)
                    .min(count)
            } else {
                count
            };
            for (index, child) in items.take(visible_limit).enumerate() {
                ui.push_id(index, |ui| {
                    let mut label = (index + 1).to_string();
                    if tree.show_item_names
                        && let Some(name) = Self::item_name(child)
                    {
                        label.push_str(" · ");
                        label.push_str(&name);
                    }
                    tree.show_field(ui, child, &label, child_depth, expand_lists);
                });
            }
            if visible_limit < count {
                let remaining = count - visible_limit;
                let step = remaining.min(Self::PREVIEW_LIST_PAGE_SIZE);
                ui.horizontal_wrapped(|ui| {
                    ui.weak(format!("Showing {visible_limit} of {count} items"));
                    if ui.button(format!("Show {step} more")).clicked() {
                        ui.data_mut(|data| {
                            data.insert_temp(limit_id, (visible_limit + step).min(count));
                        });
                        ui.ctx().request_repaint();
                    }
                    if remaining > step && ui.button(format!("Show all ({count})")).clicked() {
                        ui.data_mut(|data| data.insert_temp(limit_id, count));
                        ui.ctx().request_repaint();
                    }
                });
            }
        });
    }

    fn item_name(value: Peek<'_, 'static>) -> Option<String> {
        let value = ReflectedValue::from_peek(value).table_value()?;
        value
            .get::<EntraDirectoryObject>()
            .and_then(EntraDirectoryObject::display_name)
            .map(str::to_owned)
            .or_else(|| {
                ["display_name", "displayName", "name"]
                    .into_iter()
                    .filter_map(|field| {
                        value
                            .field(field)
                            .and_then(ReflectedValueCloudExt::cloud_table_text)
                    })
                    .find(|name| !name.trim().is_empty())
            })
    }

    fn show_header(
        &mut self,
        ui: &mut Ui,
        title: impl Into<WidgetText>,
        default_open: bool,
        show_body: impl FnOnce(&mut Self, &mut Ui),
    ) {
        let checkpoint = self
            .expansion
            .as_deref()
            .map(ReflectedTreeExpansion::checkpoint);
        let response = CollapsingHeader::new(title)
            .default_open(default_open)
            .show(ui, |ui| {
                self.level += 1;
                show_body(self, ui);
                self.level -= 1;
            });
        if let (Some(expansion), Some(checkpoint)) = (&mut self.expansion, checkpoint) {
            expansion.observe(ui, checkpoint, self.level, response.header_response.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_shell::ShellEntraGroupSelection;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::FullOutput;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::vec2;
    use eyre::Result;
    use facet::Facet;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn preview_expands_the_account_shape_at_its_field() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let shape = ShellShapeType::describe(<ShellEntraGroupSelection>::SHAPE, 2, &scope)?;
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
                        ReflectedValueTree::show_preview(
                            ui,
                            Peek::new(&shape),
                            ScrollArea::both(),
                            false,
                        );
                    },
                );
                frame.textures_delta.clear();
                frame
            };
            let position = |frame: &FullOutput, label: &str| {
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
            let initial = draw(vec![]);
            let account = position(&initial, "account · AzureBearerAuthenticationSelection")
                .expect("shape result should show an expandable account");
            assert!(position(&initial, "account_id · CloudTerrastodonAccountId").is_none());
            for pressed in [true, false] {
                draw(vec![
                    Event::PointerMoved(account),
                    Event::PointerButton {
                        pos: account,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            let expanded = draw(vec![]);
            for label in [
                "account_id · CloudTerrastodonAccountId",
                "auth_source · AzureBearerAuthSource",
                "tenant_id · AzureTenantId",
            ] {
                assert!(position(&expanded, label).is_some(), "{label}");
            }
            Ok(())
        })
    }

    #[test]
    fn preview_paginates_large_lists_and_expands_on_demand() {
        let items: Vec<String> = (0..250).map(|index| format!("item-{index:03}")).collect();
        let context = Context::default();
        context.global_style_mut(|style| style.animation_time = 0.0);
        let draw = |events| {
            let mut frame = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 6000.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ReflectedValueTree::show_preview(
                        ui,
                        Peek::new(&items),
                        ScrollArea::both(),
                        false,
                    );
                },
            );
            frame.textures_delta.clear();
            frame
        };
        let has_text = |frame: &FullOutput, needle: &str| {
            frame.shapes.iter().any(|clipped| match &clipped.shape {
                Shape::Text(text) => text.galley.text().contains(needle),
                _ => false,
            })
        };
        let position = |frame: &FullOutput, label: &str| {
            frame
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Text(text) if text.galley.text() == label => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
        };

        let initial = draw(vec![]);
        assert!(has_text(&initial, "item-000"));
        assert!(!has_text(&initial, "item-150"));
        assert!(has_text(&initial, "Showing 100 of 250 items"));

        let more = position(&initial, "Show 100 more").expect("Show 100 more button should render");
        for pressed in [true, false] {
            draw(vec![
                Event::PointerMoved(more),
                Event::PointerButton {
                    pos: more,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        let expanded = draw(vec![]);
        assert!(has_text(&expanded, "item-150"));
        assert!(has_text(&expanded, "Showing 200 of 250 items"));
    }
}
