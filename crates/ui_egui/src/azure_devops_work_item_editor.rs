use crate::azure_devops_work_item_draft::AzureDevOpsWorkItemDraft;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemForm;
use cloud_terrastodon_command::app_work::Loadable;
use std::sync::Arc;

/// The server snapshot, local edits and save result for one work item in a tab.
#[derive(Default)]
pub(crate) struct AzureDevOpsWorkItemEditor {
    pub item: Loadable<Arc<AzureDevOpsWorkItem>>,
    pub draft: Option<AzureDevOpsWorkItemDraft>,
    pub save: Loadable<()>,
    pub form: Loadable<Arc<AzureDevOpsWorkItemForm>>,
}

impl AzureDevOpsWorkItemEditor {
    pub fn is_dirty(&self) -> bool {
        self.item
            .as_loaded()
            .zip(self.draft.as_ref())
            .is_some_and(|(item, draft)| draft.has_changes(item))
    }

    pub fn is_saving(&self) -> bool {
        matches!(self.save, Loadable::Loading { .. })
    }

    pub fn is_loading(&self) -> bool {
        matches!(self.item, Loadable::Loading { .. }) || self.is_saving()
    }

    pub fn discard(&mut self) {
        self.draft = self.item.as_loaded().map(|item| item.as_ref().into());
        self.save = Loadable::NotLoaded;
    }

    pub fn publish_read(&mut self, response: Loadable<Arc<AzureDevOpsWorkItem>>) {
        self.item = response;
        self.form = Loadable::NotLoaded;
        self.discard();
    }

    pub fn publish_save(&mut self, response: Loadable<Arc<AzureDevOpsWorkItem>>) {
        if let Loadable::Loaded {
            value,
            started_at,
            finished_at,
        } = &response
        {
            self.item = Loadable::Loaded {
                value: Arc::clone(value),
                started_at: *started_at,
                finished_at: *finished_at,
            };
            self.draft = Some(value.as_ref().into());
        }
        // A failed save preserves both the edits and the revision they were based on.
        self.save = response.map(|_| ());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::azure_devops_work_item_inventory::AzureDevOpsWorkItemInventory;
    use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
    use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
    use std::time::Instant;
    use teamy_tracing::DiagnosticReport;

    #[test]
    fn editing_and_failed_save_preserve_the_revision_until_success_or_discard() -> eyre::Result<()>
    {
        let item: AzureDevOpsWorkItem = facet_json::from_str(
            r#"{
                "id": 7,
                "rev": 4,
                "url": "https://dev.azure.com/example/_apis/wit/workitems/7",
                "fields": {"System.Title": "Fix layout", "System.Description": "<p>Original</p>"}
            }"#,
        )?;
        let organization: AzureDevOpsOrganizationUrl = "example".parse()?;
        let project = "00000000-0000-0000-0000-000000000001".parse()?;
        let auth = AzureDevOpsAuthSelection::PersonalAccessToken {
            account_id: "00000000-0000-0000-0000-000000000002".parse()?,
        };
        let id = item.id;
        let now = Instant::now();
        let mut inventory = AzureDevOpsWorkItemInventory::default();
        let editor = inventory.insert_editor(organization.clone(), project, id, auth);
        editor.publish_read(Loadable::Loaded {
            value: Arc::new(item.clone()),
            started_at: now,
            finished_at: now,
        });
        editor.draft.as_mut().unwrap().description = "<p>Updated</p>".to_owned();
        editor.publish_save(Loadable::Loading { started_at: now });
        assert!(inventory.has_pending_save(&organization, project, id));
        inventory.discard(&organization, project, id);
        assert!(inventory.has_dirty_editor(&organization, project, id));

        let editor = inventory.get_mut(&organization, project, id, auth).unwrap();
        editor.publish_save(Loadable::Failed {
            error: DiagnosticReport::new(eyre::eyre!("Revision conflict")),
            started_at: now,
            finished_at: now,
        });
        inventory.retain_edits_and_saves();
        let editor = inventory.get_mut(&organization, project, id, auth).unwrap();
        assert!(editor.is_dirty());
        assert!(!editor.is_saving());
        assert_eq!(editor.item.as_loaded().unwrap().rev, 4);

        let mut updated = item;
        updated.rev = 5;
        updated.fields.description = Some("<p>Updated</p>".to_owned());
        editor.publish_save(Loadable::Loaded {
            value: Arc::new(updated),
            started_at: now,
            finished_at: now,
        });
        assert!(!editor.is_dirty());
        assert_eq!(editor.item.as_loaded().unwrap().rev, 5);
        assert!(editor.save.as_loaded().is_some());
        Ok(())
    }
}
