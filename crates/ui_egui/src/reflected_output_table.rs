use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_output_rows::ReflectedOutputRows;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use crate::windows::resource_groups_window::resource_group_columns;
use cloud_terrastodon_azure::AzureResourceGroup;
use cloud_terrastodon_shell::ShellPipelineShape;
use cloud_terrastodon_shell::ShellShapeType;
use cloud_terrastodon_ui_shell::reflected_field_shape::ReflectedFieldShape;
use eframe::egui::Id;
use eframe::egui::Ui;
use facet::Def;
use facet::DynValueKind;
use facet::Shape;
use facet::Type;
use facet::UserType;
use facet_reflect::Peek;
use std::collections::HashSet;

/// An inventory table projected from an existing structured command result.
pub(crate) struct ReflectedOutputTable<'a> {
    rows: ReflectedOutputRows<'a>,
    columns: Vec<ReflectedTableColumn>,
    projected_fields: &'a [(String, &'static Shape)],
}

impl<'a> ReflectedOutputTable<'a> {
    pub(crate) fn new(value: Peek<'a, 'static>) -> Option<Self> {
        Self::new_with_shape(value, None)
    }

    pub(crate) fn new_with_shape(
        value: Peek<'a, 'static>,
        pipeline_shape: Option<&'a ShellPipelineShape>,
    ) -> Option<Self> {
        let value = value.innermost_peek();
        if let Some(shape @ ShellPipelineShape::Projection { fields, list }) = pipeline_shape {
            let rows = if !list {
                ReflectedOutputRows::Record(value)
            } else if let Ok(rows) = value.into_list_like() {
                ReflectedOutputRows::List(rows)
            } else {
                ReflectedOutputRows::DynamicArray(value.into_dynamic_value().ok()?)
            };
            return Some(Self {
                rows,
                columns: Self::columns_for_pipeline_shape(shape),
                projected_fields: fields,
            });
        }
        if let Some(row) = match value.shape().def {
            Def::List(list) => Some(list.t),
            Def::Array(array) => Some(array.t),
            Def::Slice(slice) => Some(slice.t),
            _ => None,
        } {
            let list = value.into_list_like().ok()?;
            let mut columns = Self::columns(row);
            if columns.is_empty()
                && let Some(shape) = pipeline_shape
            {
                columns = Self::columns_for_pipeline_shape(shape);
            }
            if columns.is_empty() && matches!(row.def, Def::DynamicValue(_)) {
                columns = Self::columns_for_dynamic_rows(list.iter());
                if columns.is_empty() && Self::has_scalar_dynamic_rows(list.iter()) {
                    columns.push(ReflectedTableColumn::new("Value", ""));
                }
            }
            if columns.is_empty() {
                return None;
            }
            return Some(Self {
                rows: ReflectedOutputRows::List(list),
                columns,
                projected_fields: &[],
            });
        }

        if let Ok(dynamic) = value.into_dynamic_value()
            && let Some(items) = dynamic.array_iter()
        {
            let mut columns = pipeline_shape
                .map(Self::columns_for_pipeline_shape)
                .unwrap_or_default();
            if columns.is_empty() {
                columns = Self::columns_for_dynamic_rows(items);
            }
            if columns.is_empty()
                && let Some(items) = dynamic.array_iter()
                && Self::has_scalar_dynamic_rows(items)
            {
                columns.push(ReflectedTableColumn::new("Value", ""));
            }
            if columns.is_empty() {
                return None;
            }
            return Some(Self {
                rows: ReflectedOutputRows::DynamicArray(dynamic),
                columns,
                projected_fields: &[],
            });
        }

        None
    }

    pub(crate) fn show(&self, ui: &mut Ui, id: Id, height: f32) -> Option<PortalTabOpen> {
        let resolve = |_: Peek<'_, 'static>, name: &str| {
            self.projected_fields
                .iter()
                .find(|(field, _)| field == name)
                .map(|(_, shape)| ReflectedFieldShape::Value(shape))
        };
        ReflectedTable::new(id, &self.columns)
            .without_selection()
            .with_object_inspector()
            .show_inline_rows(
                ui,
                height,
                self.rows.len(),
                |index| {
                    self.rows
                        .get(index)
                        .map(|row| ReflectedValue::from_peek(row).with_field_shapes(&resolve))
                },
                None,
            )
    }

    /// Derive columns from a known static [`ShellPipelineShape`] (reflected struct,
    /// field projection, or foreign record contract), even before rows arrive or when
    /// runtime rows are stored as dynamic values.
    pub(crate) fn columns_for_pipeline_shape(
        shape: &ShellPipelineShape,
    ) -> Vec<ReflectedTableColumn> {
        match shape {
            ShellPipelineShape::Reflected { .. }
            | ShellPipelineShape::Serialized(_)
            | ShellPipelineShape::List(_) => shape
                .static_row_shape()
                .map(Self::columns)
                .unwrap_or_default(),
            ShellPipelineShape::Projection { fields, .. } => fields
                .iter()
                .map(|(name, _)| ReflectedTableColumn::from_dynamic_field(name.clone()))
                .collect(),
            ShellPipelineShape::Foreign(foreign) => {
                if let Some(fields) = foreign.record_fields() {
                    fields
                        .into_iter()
                        .map(ReflectedTableColumn::from_dynamic_field)
                        .collect()
                } else if foreign.is_scalar_list() {
                    vec![ReflectedTableColumn::new("Value", "")]
                } else {
                    Vec::new()
                }
            }
        }
    }

    /// Derive columns dynamically from the actual object keys observed across `rows`.
    /// Preserves the first object row's key order and appends any additional keys
    /// discovered in subsequent rows.
    pub(crate) fn columns_for_dynamic_rows<'b>(
        rows: impl IntoIterator<Item = Peek<'b, 'static>>,
    ) -> Vec<ReflectedTableColumn> {
        let mut seen = HashSet::new();
        let mut ordered = Vec::new();
        for row in rows {
            let Some(unwrapped) = ReflectedValue::from_peek(row).table_value() else {
                continue;
            };
            if let Ok(dynamic) = unwrapped.peek().into_dynamic_value()
                && let Some(entries) = dynamic.object_iter()
            {
                for (key, _) in entries {
                    if seen.insert(key.to_owned()) {
                        ordered.push(key.to_owned());
                    }
                }
            }
        }
        ordered
            .into_iter()
            .map(ReflectedTableColumn::from_dynamic_field)
            .collect()
    }

    fn has_scalar_dynamic_rows<'b>(rows: impl IntoIterator<Item = Peek<'b, 'static>>) -> bool {
        let mut saw_scalar = false;
        for row in rows {
            let Some(unwrapped) = ReflectedValue::from_peek(row).table_value() else {
                continue;
            };
            let Ok(dynamic) = unwrapped.peek().into_dynamic_value() else {
                return false;
            };
            match dynamic.kind() {
                DynValueKind::Array | DynValueKind::Object => return false,
                DynValueKind::Null => {}
                _ => saw_scalar = true,
            }
        }
        saw_scalar
    }

    pub(crate) fn columns(mut row: &'static Shape) -> Vec<ReflectedTableColumn> {
        loop {
            row = match row.def {
                Def::Pointer(pointer) if let Some(pointee) = pointer.pointee => pointee,
                Def::Option(option) => option.t,
                _ => break,
            };
        }
        if row.is_type::<AzureResourceGroup>() {
            return resource_group_columns(true);
        }
        if row.is_type::<ShellShapeType>()
            || matches!(row.def, Def::List(_) | Def::Array(_) | Def::Slice(_))
        {
            return Vec::new();
        }
        if matches!(row.def, Def::Scalar)
            || row.inner.is_some()
            || row
                .effective_proxy(Some("json"))
                .is_some_and(|proxy| matches!(proxy.shape.def, Def::Scalar))
        {
            return vec![ReflectedTableColumn::new("Value", "")];
        }
        match row.ty {
            Type::User(UserType::Struct(record)) => record
                .fields
                .iter()
                .filter(|field| {
                    !field.is_sensitive() && !field.should_skip_serializing_unconditional()
                })
                .map(ReflectedTableColumn::from_field)
                .collect(),
            Type::User(UserType::Enum(_)) => vec![ReflectedTableColumn::new("Value", "")],
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reflected_value::ReflectedValue;
    use facet::Facet;
    use facet_value::Value;
    use std::sync::Arc;

    #[derive(Facet)]
    struct Row {
        #[facet(rename = "display_name")]
        name: String,
        #[facet(sensitive)]
        credential: String,
    }

    #[test]
    fn derives_columns_from_an_empty_shared_collection_without_sensitive_fields() {
        let rows = Arc::new(Vec::<Arc<Row>>::new());
        let table = ReflectedOutputTable::new(Peek::new(&rows)).unwrap();
        assert!(table.rows.is_empty());
        let [column] = table.columns.as_slice() else {
            panic!("expected one visible field");
        };
        assert_eq!(column.field.as_ref(), "name");
        assert_eq!(column.label, "Display name");
    }

    #[test]
    fn scalar_collections_project_the_whole_value() {
        let rows = [41, 17];
        let table = ReflectedOutputTable::new(Peek::new(&rows)).unwrap();
        let [column] = table.columns.as_slice() else {
            panic!("expected a scalar column");
        };
        let first = ReflectedValue::from_peek(table.rows.get(0).unwrap());
        assert_eq!(
            first
                .column(column.field.as_ref())
                .and_then(ReflectedValue::table_text)
                .as_deref(),
            Some("41")
        );
    }

    #[test]
    fn resource_group_results_use_the_inventory_columns() {
        let groups = Vec::<Arc<AzureResourceGroup>>::new();
        let table = ReflectedOutputTable::new(Peek::new(&groups)).unwrap();
        let labels: Vec<_> = table
            .columns
            .iter()
            .map(|column| column.label.as_ref())
            .collect();
        assert_eq!(labels, ["Name", "Subscription", "Location"]);
        assert_eq!(table.columns[0].link_field, Some("id"));
    }

    #[test]
    fn scalar_proxied_organization_url_collections_render_url_values() -> eyre::Result<()> {
        use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
        use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganization;

        let url: AzureDevOpsOrganizationUrl = "https://dev.azure.com/synthetic".parse()?;
        let bare_rows = vec![url.clone()];
        let bare_table = ReflectedOutputTable::new(Peek::new(&bare_rows)).unwrap();
        assert_eq!(bare_table.columns.len(), 1);
        assert_eq!(bare_table.columns[0].label, "Value");
        assert_eq!(
            ReflectedValue::from_peek(bare_table.rows.get(0).unwrap())
                .column(bare_table.columns[0].field.as_ref())
                .and_then(ReflectedValue::table_text)
                .as_deref(),
            Some("https://dev.azure.com/synthetic")
        );

        let tracked = vec![TrackedAzureDevOpsOrganization {
            url,
            tenant_id: None,
        }];
        let tracked_table = ReflectedOutputTable::new(Peek::new(&tracked)).unwrap();
        assert_eq!(tracked_table.columns[0].field.as_ref(), "url");
        assert_eq!(
            ReflectedValue::from_peek(tracked_table.rows.get(0).unwrap())
                .column("url")
                .and_then(ReflectedValue::table_text)
                .as_deref(),
            Some("https://dev.azure.com/synthetic")
        );
        Ok(())
    }

    #[test]
    fn discovers_columns_dynamically_from_heterogeneous_json_objects_without_whitelist()
    -> eyre::Result<()> {
        let rows: Vec<Value> = facet_json::from_str(
            r#"[
                {
                    "id": "/subscriptions/00000000-0000-4000-8000-000000000001/resourceGroups/rg-a/providers/Microsoft.Compute/virtualMachineScaleSets/vmss-1",
                    "name": "vmss-1",
                    "type": "microsoft.compute/virtualmachinescalesets",
                    "sku": {"name": "Standard_B2s", "tier": "Standard", "capacity": 1}
                },
                {
                    "id": "/subscriptions/00000000-0000-4000-8000-000000000001/resourceGroups/rg-a/providers/Microsoft.Storage/storageAccounts/st1",
                    "name": "st1",
                    "type": "microsoft.storage/storageaccounts",
                    "custom_metric": 42,
                    "properties": {"provisioningState": "Succeeded"}
                }
            ]"#,
        )?;
        let table = ReflectedOutputTable::new(Peek::new(&rows)).unwrap();
        let fields: Vec<_> = table
            .columns
            .iter()
            .map(|column| column.field.as_ref())
            .collect();
        // Every observed key appears, with first-row keys first and later-row extras appended.
        assert_eq!(
            fields.len(),
            6,
            "expected all 6 observed keys across both rows: {fields:?}"
        );
        for key in ["id", "name", "type", "sku", "custom_metric", "properties"] {
            assert!(
                fields.contains(&key),
                "missing dynamically discovered key {key:?} in {fields:?}"
            );
        }
        assert!(table.columns.iter().all(|column| column.can_group));
        let custom_col = table
            .columns
            .iter()
            .find(|column| column.field.as_ref() == "custom_metric")
            .unwrap();
        assert_eq!(custom_col.label.as_ref(), "Custom metric");

        // Also works for a single dynamic JSON array value (`Value::Array`).
        let array_value: Value = facet_json::from_str(r#"[{"key":"hello","value":{"Ok":"hi"}}]"#)?;
        let array_table = ReflectedOutputTable::new(Peek::new(&array_value)).unwrap();
        let array_fields: Vec<_> = array_table
            .columns
            .iter()
            .map(|column| column.field.as_ref())
            .collect();
        assert!(array_fields.contains(&"key"));
        assert!(array_fields.contains(&"value"));

        // Nested arrays of arrays remain None so the tree presentation handles them.
        let nested_arrays: Value = facet_json::from_str(r#"[[{"name":"a"}],[{"name":"b"}]]"#)?;
        assert!(ReflectedOutputTable::new(Peek::new(&nested_arrays)).is_none());
        Ok(())
    }

    #[test]
    fn derives_columns_from_pipeline_projection_even_when_rows_are_empty() {
        let shape = ShellPipelineShape::Projection {
            fields: vec![
                ("tenant_id".to_owned(), String::SHAPE),
                ("resource_group".to_owned(), String::SHAPE),
            ],
            list: true,
        };
        let empty_rows: Vec<Value> = Vec::new();
        let table = ReflectedOutputTable::new_with_shape(Peek::new(&empty_rows), Some(&shape))
            .expect("empty dynamic rows with known projection should build table");
        let fields: Vec<_> = table
            .columns
            .iter()
            .map(|column| column.field.as_ref())
            .collect();
        assert_eq!(fields, ["tenant_id", "resource_group"]);
    }
}
