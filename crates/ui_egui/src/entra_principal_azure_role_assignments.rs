use crate::capture_gui_failure::capture_gui_failure;
use crate::entra_role_assignment_row::EntraRoleAssignmentRow;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use cloud_terrastodon_azure::EntraPrincipalAzureRoleAssignmentReport;
use eframe::egui::CollapsingHeader;
use eframe::egui::Id;
use eframe::egui::Ui;
use std::collections::HashMap;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::DiagnosticReportView;

/// Display rows for an Entra principal's Azure roles and a diagnostic for partial results.
#[derive(Debug)]
pub(crate) struct EntraPrincipalAzureRoleAssignments {
    rows: Vec<EntraRoleAssignmentRow>,
    membership_error: Option<DiagnosticReport>,
}

impl From<EntraPrincipalAzureRoleAssignmentReport> for EntraPrincipalAzureRoleAssignments {
    fn from(report: EntraPrincipalAzureRoleAssignmentReport) -> Self {
        let rows = report
            .assignments
            .into_iter()
            .map(|record| {
                let mut row = EntraRoleAssignmentRow::from((
                    record.assignment.as_ref(),
                    record.role_definition.as_ref(),
                ));
                if record.assigned_group.is_some() {
                    row.assigned_via = "Group";
                    row.assigned_group = record.assigned_group;
                }
                row
            })
            .collect();
        let membership_error = report.membership_failure.map(|failure| {
            capture_gui_failure(
                failure.report,
                "Could not load group memberships for Azure role assignments",
            )
        });
        Self {
            rows,
            membership_error,
        }
    }
}

impl EntraPrincipalAzureRoleAssignments {
    pub(crate) fn show(
        &self,
        ui: &mut Ui,
        id: Id,
        checked: &mut HashMap<Id, bool>,
    ) -> Option<PortalTabOpen> {
        if let Some(error) = &self.membership_error {
            CollapsingHeader::new(
                "Group memberships could not be loaded. Showing direct assignments.",
            )
            .id_salt(id)
            .show(ui, |ui| DiagnosticReportView::new(error).show(ui));
        }
        let columns = [
            ReflectedTableColumn::new("Role", "role")
                .with_width(220.0)
                .groupable(),
            ReflectedTableColumn::new("Scope", "scope")
                .with_link("azure_scope")
                .groupable(),
            ReflectedTableColumn::new("Assigned through", "assigned_via")
                .with_width(125.0)
                .groupable(),
            ReflectedTableColumn::new("Group ID", "assigned_group")
                .with_link("assigned_group")
                .with_width(240.0),
            ReflectedTableColumn::new("Condition", "condition").with_width(140.0),
        ];
        ReflectedTable::new(id, &columns)
            .with_result_count()
            .show_explorable(ui, &self.rows, |row| id.with(&row.id), checked)
    }
}
