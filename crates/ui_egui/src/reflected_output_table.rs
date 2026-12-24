use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::windows::resource_groups_window::resource_group_columns;
use cloud_terrastodon_azure::AzureResourceGroup;
use cloud_terrastodon_shell::ShellShapeType;
use eframe::egui::Id;
use eframe::egui::Ui;
use facet::Def;
use facet::Shape;
use facet::Type;
use facet::UserType;
use facet_reflect::Peek;
use facet_reflect::PeekListLike;

/// An inventory table projected from an existing structured command result.
pub(crate) struct ReflectedOutputTable<'a> {
    rows: PeekListLike<'a, 'static>,
    columns: Vec<ReflectedTableColumn>,
}

impl<'a> ReflectedOutputTable<'a> {
    pub(crate) fn new(value: Peek<'a, 'static>) -> Option<Self> {
        let value = value.innermost_peek();
        let row = match value.shape().def {
            Def::List(list) => list.t,
            Def::Array(array) => array.t,
            Def::Slice(slice) => slice.t,
            _ => return None,
        };
        let columns = Self::columns(row);
        if columns.is_empty() {
            return None;
        }
        Some(Self {
            rows: value.into_list_like().ok()?,
            columns,
        })
    }

    pub(crate) fn show(&self, ui: &mut Ui, id: Id, height: f32) -> Option<PortalTabOpen> {
        ReflectedTable::new(id, &self.columns)
            .without_selection()
            .with_object_inspector()
            .show_inline(ui, height, self.rows)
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
        assert_eq!(column.field, "name");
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
                .column(column.field)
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
                .column(bare_table.columns[0].field)
                .and_then(ReflectedValue::table_text)
                .as_deref(),
            Some("https://dev.azure.com/synthetic")
        );

        let tracked = vec![TrackedAzureDevOpsOrganization {
            url,
            tenant_id: None,
        }];
        let tracked_table = ReflectedOutputTable::new(Peek::new(&tracked)).unwrap();
        assert_eq!(tracked_table.columns[0].field, "url");
        assert_eq!(
            ReflectedValue::from_peek(tracked_table.rows.get(0).unwrap())
                .column("url")
                .and_then(ReflectedValue::table_text)
                .as_deref(),
            Some("https://dev.azure.com/synthetic")
        );
        Ok(())
    }
}
