use crate::azure_devops_work_item_editor::AzureDevOpsWorkItemEditor;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use std::collections::HashMap;

type Editors = HashMap<
    (
        AzureDevOpsProjectId,
        AzureDevOpsWorkItemId,
        AzureDevOpsAuthSelection,
    ),
    AzureDevOpsWorkItemEditor,
>;

/// Work-item drafts are local to the tab and the credential that read the item.
#[derive(Default)]
pub(crate) struct AzureDevOpsWorkItemInventory(HashMap<AzureDevOpsOrganizationUrl, Editors>);

impl AzureDevOpsWorkItemInventory {
    pub fn get(
        &self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
        authentication: AzureDevOpsAuthSelection,
    ) -> Option<&AzureDevOpsWorkItemEditor> {
        self.0
            .get(organization)?
            .get(&(project, id, authentication))
    }

    pub fn get_mut(
        &mut self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
        authentication: AzureDevOpsAuthSelection,
    ) -> Option<&mut AzureDevOpsWorkItemEditor> {
        self.0
            .get_mut(organization)?
            .get_mut(&(project, id, authentication))
    }

    pub fn insert_editor(
        &mut self,
        organization: AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
        authentication: AzureDevOpsAuthSelection,
    ) -> &mut AzureDevOpsWorkItemEditor {
        self.0
            .entry(organization)
            .or_default()
            .entry((project, id, authentication))
            .or_default()
    }

    pub fn has_dirty_editor(
        &self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
    ) -> bool {
        self.matching(organization, project, id)
            .any(AzureDevOpsWorkItemEditor::is_dirty)
    }

    pub fn has_pending_save(
        &self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
    ) -> bool {
        self.matching(organization, project, id)
            .any(AzureDevOpsWorkItemEditor::is_saving)
    }

    pub fn discard(
        &mut self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
    ) {
        if let Some(editors) = self.0.get_mut(organization) {
            for ((editor_project, editor_id, _), editor) in editors {
                if (*editor_project, *editor_id) == (project, id) && !editor.is_saving() {
                    editor.discard();
                }
            }
        }
    }

    pub fn is_loading(&self) -> bool {
        self.0
            .values()
            .flat_map(HashMap::values)
            .any(AzureDevOpsWorkItemEditor::is_loading)
    }

    // Account catalogue changes can refresh the pane's inventory while its draft is open.
    pub fn retain_edits_and_saves(&mut self) {
        for editors in self.0.values_mut() {
            editors.retain(|_, editor| editor.is_dirty() || editor.is_saving());
        }
        self.0.retain(|_, editors| !editors.is_empty());
    }

    fn matching(
        &self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
    ) -> impl Iterator<Item = &AzureDevOpsWorkItemEditor> {
        self.0
            .get(organization)
            .into_iter()
            .flat_map(HashMap::iter)
            .filter_map(move |((editor_project, editor_id, _), editor)| {
                ((*editor_project, *editor_id) == (project, id)).then_some(editor)
            })
    }
}
