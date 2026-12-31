use crate::icons::page_icon;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_output_table::ReflectedOutputTable;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_table_row_details::ReflectedTableRowDetails;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use crate::stream_arrival::StreamArrival;
use cloud_terrastodon_azure::EntraGroupId;
use cloud_terrastodon_azure::EntraServicePrincipalObjectId;
use cloud_terrastodon_azure::EntraUserId;
use cloud_terrastodon_shell::ShellMappedEntry;
use cloud_terrastodon_shell::ShellPipelineShape;
use cloud_terrastodon_ui_shell::reflected_field_shape::ReflectedFieldShape;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use facet_reflect::Peek;
use facet_reflect::PeekListLike;

/// Display source keys as rows and each mapped value beneath its source row.
pub(super) struct NotebookMappedTable {
    pub demo_mode: bool,
}

impl NotebookMappedTable {
    pub(super) fn item_fields(
        shape: Option<&ShellPipelineShape>,
    ) -> impl Fn(Peek<'_, 'static>, &str) -> Option<ReflectedFieldShape> + '_ {
        move |_, name| match shape? {
            ShellPipelineShape::Projection { fields, .. } => fields
                .iter()
                .find(|(field, _)| field == name)
                .map(|(_, ty)| ReflectedFieldShape::Value(ty)),
            shape => ReflectedFieldShape::Value(shape.static_row_shape()?).child(name),
        }
    }

    pub(super) fn entry_field(entry: &ShellMappedEntry, name: &str) -> Option<ReflectedFieldShape> {
        match name {
            "key" => entry.key_shape.map(ReflectedFieldShape::Value),
            "value" => match entry.value_shape.as_ref()? {
                ShellPipelineShape::List(item) => Some(ReflectedFieldShape::List(item)),
                ShellPipelineShape::Reflected { value, .. }
                | ShellPipelineShape::Serialized(value) => Some(ReflectedFieldShape::Value(value)),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn directory_columns(
        row: ReflectedValue<'_>,
        demo_mode: bool,
    ) -> Option<Vec<ReflectedTableColumn>> {
        let row = row.directory_payload();
        row.field("id")?;
        let has_odata_type = row.field("@odata.type").is_some();
        if !has_odata_type && Self::directory_open(row).is_none() {
            return None;
        }
        let mut columns = Vec::new();
        if !demo_mode {
            let display_field = if row.field("displayName").is_some() {
                "displayName"
            } else {
                "display_name"
            };
            columns.push(
                ReflectedTableColumn::new("Display name", display_field)
                    .with_width(200.0)
                    .with_link("id")
                    .with_navigation(Self::directory_open),
            );
            if let Some(upn_field) = ["userPrincipalName", "user_principal_name"]
                .into_iter()
                .find(|field| row.field(field).is_some())
            {
                columns.extend([
                    ReflectedTableColumn::new("User principal name", upn_field).with_width(200.0),
                    ReflectedTableColumn::new("Email", "mail").with_width(200.0),
                ]);
            }
        }
        if has_odata_type {
            columns.push(
                ReflectedTableColumn::new("Type", "@odata.type")
                    .with_width(180.0)
                    .groupable(),
            );
        }
        columns.push(
            ReflectedTableColumn::new("Object ID", "id")
                .with_width(238.0)
                .with_link("id")
                .with_navigation(Self::directory_open),
        );
        Some(columns)
    }

    fn directory_open(row: ReflectedValue<'_>) -> Option<PortalTabOpen> {
        let row = row.directory_payload();
        let id = row.column("id")?;
        if let Some(
            target @ (PortalTabTarget::EntraGroup(_)
            | PortalTabTarget::EntraUser(_)
            | PortalTabTarget::EntraServicePrincipal(_)),
        ) = id.navigation_target()
        {
            return Some(PortalTabOpen::Current(target));
        }

        // Row operations can materialize typed objects as dynamic Graph records.
        // A bare GUID alone cannot identify which directory page to open.
        let kind = row
            .field("@odata.type")
            .and_then(ReflectedValueCloudExt::cloud_table_text);
        let kind = kind.as_deref().or_else(|| {
            if ["userPrincipalName", "user_principal_name"]
                .into_iter()
                .any(|field| row.field(field).is_some())
            {
                Some("#microsoft.graph.user")
            } else if ["securityEnabled", "security_enabled"]
                .into_iter()
                .any(|field| row.field(field).is_some())
            {
                Some("#microsoft.graph.group")
            } else {
                None
            }
        })?;
        let id = id.cloud_table_text()?;
        let target = match kind {
            "#microsoft.graph.user" => PortalTabTarget::EntraUser(id.parse::<EntraUserId>().ok()?),
            "#microsoft.graph.group" => {
                PortalTabTarget::EntraGroup(id.parse::<EntraGroupId>().ok()?)
            }
            "#microsoft.graph.servicePrincipal" => PortalTabTarget::EntraServicePrincipal(
                id.parse::<EntraServicePrincipalObjectId>().ok()?,
            ),
            _ => return None,
        };
        Some(PortalTabOpen::Current(target))
    }

    fn mapped_key_open(row: ReflectedValue<'_>) -> Option<PortalTabOpen> {
        Self::directory_open(row.column("key")?).map(|open| {
            open.with_directory_account(
                row.get::<ShellMappedEntry>()
                    .and_then(|entry| entry.key_account),
            )
        })
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        height: f32,
        rows: PeekListLike<'_, 'static>,
        arrivals: &[StreamArrival],
    ) -> Option<PortalTabOpen> {
        let group_key = rows
            .get(0)
            .map(ReflectedValue::from_peek)
            .and_then(|row| row.field("key"))
            .and_then(|key| {
                key.field("id")?;
                if key.field("securityEnabled").is_some() {
                    Some("key.securityEnabled")
                } else if key.field("security_enabled").is_some() {
                    Some("key.security_enabled")
                } else {
                    None
                }
            });
        let mut columns = Vec::new();
        if let Some(security_field) = group_key {
            let icon = |_: &Ui, _: ReflectedValue<'_>| Some(page_icon(PortalPage::EntraGroups));
            let id = ReflectedTableColumn::new("Object ID", "key.id")
                .with_link("key.id")
                .with_navigation(Self::mapped_key_open);
            if self.demo_mode {
                columns.push(id.with_icon(icon));
            } else {
                let display_name = rows.get(0).map(ReflectedValue::from_peek).and_then(|row| {
                    ["key.displayName", "key.display_name"]
                        .into_iter()
                        .find(|field| row.column(field).is_some())
                });
                // A selection captured in demo mode has no display name.
                if let Some(display_name) = display_name {
                    columns.push(
                        ReflectedTableColumn::new("Display name", display_name)
                            .with_width(220.0)
                            .with_icon(icon)
                            .with_link("key.id")
                            .with_navigation(Self::mapped_key_open),
                    );
                }
                columns.push(id);
            }
            columns.push(
                ReflectedTableColumn::new("Security enabled", security_field)
                    .with_width(112.0)
                    .groupable(),
            );
            columns.push(
                ReflectedTableColumn::new("Visibility", "key.visibility")
                    .with_width(96.0)
                    .groupable(),
            );
        } else if self.demo_mode && !rows.is_empty() {
            ui.weak("Mapped results are hidden in demo mode.");
            return None;
        } else {
            columns.push(ReflectedTableColumn::new("Key", "key"));
        }
        if !self.demo_mode {
            columns.push(ReflectedTableColumn::new("Result", "value"));
        }
        StreamArrival::prepend_columns(&mut columns, arrivals);
        let id = ui.make_persistent_id(("mapped-results", self.demo_mode));
        ReflectedTable::new(id, &columns)
            .with_search_hint(if group_key.is_some() {
                "Search groups"
            } else {
                "Search mapped keys"
            })
            .without_selection()
            .with_row_expansion_controls()
            .with_object_inspector()
            .show_inline_rows(
                ui,
                height,
                rows.len(),
                |index| {
                    rows.get(index)
                        .map(|row| ReflectedValue::from_peek(row).with_arrival(arrivals.get(index)))
                },
                Some(self),
            )
    }
}

impl<'row> ReflectedTableRowDetails<'row, PortalTabOpen> for NotebookMappedTable {
    fn height(&self, row: ReflectedValue<'row>) -> f32 {
        row.field("value")
            .and_then(ReflectedValue::dynamic)
            .and_then(|value| value.array_len())
            .map_or(180.0, |count| {
                if count == 0 {
                    36.0
                } else {
                    (count as f32 * 30.0 + 102.0).min(350.0)
                }
            })
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        row: ReflectedValue<'row>,
        height: f32,
    ) -> Option<PortalTabOpen> {
        let value = row.field("value")?;
        let array = value.dynamic();
        let Some((array, count)) = array.and_then(|array| Some((array, array.array_len()?))) else {
            if self.demo_mode {
                ui.weak("Mapped value is hidden in demo mode.");
            } else {
                ScrollArea::both()
                    .id_salt("mapped-value")
                    .max_height(height - 12.0)
                    .show(ui, |ui| value.show(ui));
            }
            return None;
        };
        if count == 0 {
            ui.weak("No entries");
            return None;
        }
        let directory_columns = array
            .array_get(0)
            .map(ReflectedValue::from_peek)
            .and_then(|row| Self::directory_columns(row, self.demo_mode));
        if self.demo_mode && directory_columns.is_none() {
            ui.weak("Mapped entries are hidden in demo mode.");
            return None;
        }

        let directory_objects = directory_columns.is_some();
        let columns = directory_columns.unwrap_or_else(|| {
            let discovered = ReflectedOutputTable::columns_for_dynamic_rows(
                (0..count).filter_map(|index| array.array_get(index)),
            );
            if discovered.is_empty() {
                vec![ReflectedTableColumn::new("Value", "")]
            } else {
                discovered
            }
        });
        let account = row
            .get::<ShellMappedEntry>()
            .and_then(|entry| entry.key_account);
        let resolve = Self::item_fields(
            row.get::<ShellMappedEntry>()
                .and_then(|entry| entry.value_shape.as_ref()),
        );
        let id = ui.make_persistent_id(("mapped-value-entries", self.demo_mode));
        ReflectedTable::new(id, &columns)
            .scope_links(&|link| link.with_directory_account(account))
            .with_search_hint(if directory_objects {
                "Search directory objects"
            } else {
                "Search mapped entries"
            })
            .without_selection()
            .with_object_inspector()
            .show_inline_rows(
                ui,
                height - 54.0,
                count,
                |index| {
                    array
                        .array_get(index)
                        .map(|peek| ReflectedValue::from_peek(peek).with_field_shapes(&resolve))
                },
                None,
            )
    }

    fn inspectable_value(&self, row: ReflectedValue<'row>) -> Option<ReflectedValue<'row>> {
        if self.demo_mode {
            return None;
        }
        Some(row.with_field_shapes(&|peek, name| {
            Self::entry_field(peek.get::<ShellMappedEntry>().ok()?, name)
        }))
    }
}
