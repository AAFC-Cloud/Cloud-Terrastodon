use crate::portal_resource_output_target::PortalResourceOutputTarget;
use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_azure::AzureStorageAccountId;
use cloud_terrastodon_shell::PortalTabUiState;
use std::path::Path;

pub(crate) type PortalTabs =
    cloud_terrastodon_ui_shell::portal_tabs::PortalTabs<PortalTabTarget, PortalTabUiState>;

pub(crate) trait PortalTabsCloudExt {
    fn active_ui_mut(&mut self) -> &mut PortalTabUiState;
    fn has_local_path(&self, path: &Path) -> bool;
    fn has_storage_account(&self, id: &AzureStorageAccountId) -> bool;
}

impl PortalTabsCloudExt for PortalTabs {
    fn active_ui_mut(&mut self) -> &mut PortalTabUiState {
        self.active_meta_mut()
    }

    fn has_local_path(&self, path: &Path) -> bool {
        self.iter()
            .any(|(_, tab, _)| matches!(tab.target(), PortalTabTarget::LocalPath(other) if other == path))
    }

    fn has_storage_account(&self, id: &AzureStorageAccountId) -> bool {
        self.iter().any(|(_, tab, _)| match tab.target() {
            PortalTabTarget::StorageAccount(other)
            | PortalTabTarget::ScopeView {
                scope: PortalResourceScope::StorageAccount(other),
                ..
            }
            | PortalTabTarget::ResourceOutput {
                resource:
                    PortalResourceOutputTarget::StorageAccount(other)
                    | PortalResourceOutputTarget::Scope(PortalResourceScope::StorageAccount(other)),
                ..
            } => other == id,
            PortalTabTarget::StorageContainer(container) => &container.storage_account_id == id,
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_page::PortalPage;
    use crate::portal_scope_view::PortalScopeView;
    use cloud_terrastodon_app::OutputFormat;
    use cloud_terrastodon_azure::AzureResourceGroupId;

    #[test]
    fn switching_scope_blades_replaces_only_the_displayed_visit() -> eyre::Result<()> {
        let scope = PortalResourceScope::ResourceGroup(AzureResourceGroupId::try_new(
            "00000000-0000-0000-0000-000000000001",
            "synthetic-group",
        )?);
        let overview = scope.overview();
        let activity = PortalTabTarget::ScopeView {
            scope: scope.clone(),
            view: PortalScopeView::ActivityLog,
        };
        let access = PortalTabTarget::ScopeView {
            scope,
            view: PortalScopeView::AccessControl,
        };
        let inventory = PortalTabTarget::Page(PortalPage::ResourceGroups);
        let home = PortalTabTarget::Page(PortalPage::Home);
        let mut tabs = PortalTabs::default();
        tabs.open(inventory.clone());
        tabs.open(overview.clone());
        tabs.keep_open(0);

        tabs.replace_current(activity);
        tabs.replace_current(access.clone());
        assert!(tabs.back());
        assert_eq!(tabs.active(), &inventory);
        assert!(tabs.forward());
        assert_eq!(tabs.active(), &access);

        let next = PortalTabTarget::Page(PortalPage::Logs);
        tabs.navigate_current(next.clone());
        assert!(tabs.back());
        tabs.replace_current(overview.clone());
        assert_eq!(
            tabs.history(),
            (&[home, inventory, overview, next.clone()][..], 2)
        );
        assert_eq!(tabs.len(), 1);
        assert!(!tabs.iter().next().unwrap().1.preview);
        assert!(tabs.forward());
        assert_eq!(tabs.active(), &next);
        Ok(())
    }

    #[test]
    fn storage_account_output_uses_preview_navigation() -> eyre::Result<()> {
        use PortalTabTarget::Page;
        use PortalTabTarget::ResourceOutput;
        use PortalTabTarget::StorageAccount;

        let id = concat!(
            "/subscriptions/00000000-0000-0000-0000-000000000001",
            "/resourceGroups/synthetic-group",
            "/providers/Microsoft.Storage/storageAccounts/syntheticstore",
        )
        .parse::<AzureStorageAccountId>()?;
        let mut tabs = PortalTabs::default();
        let detail = StorageAccount(id.clone());
        let output = ResourceOutput {
            resource: PortalResourceOutputTarget::StorageAccount(id.clone()),
            format: OutputFormat::Json,
        };

        tabs.open(Page(PortalPage::StorageAccounts));
        tabs.open(detail.clone());
        assert_eq!(tabs.len(), 1);
        assert_eq!(tabs.active(), &detail);
        assert!(tabs.iter().next().unwrap().1.preview);

        tabs.open(output.clone());
        assert_eq!(tabs.active(), &output);
        assert_eq!(tabs.len(), 1);
        assert!(tabs.iter().next().unwrap().1.preview);
        assert!(tabs.back());
        assert_eq!(tabs.active(), &detail);
        assert!(tabs.forward());
        assert_eq!(tabs.active(), &output);

        // The overview breadcrumb replaces the output preview in the same tab.
        tabs.open(detail.clone());
        assert_eq!(tabs.len(), 1);
        assert_eq!(tabs.active(), &detail);

        tabs.keep_open(0);
        tabs.open(output.clone());
        assert_eq!(tabs.len(), 2);
        assert!(tabs.iter().nth(1).unwrap().1.preview);
        assert_eq!(tabs.history(), (&[detail.clone(), output.clone()][..], 1));
        tabs.open(detail.clone());
        assert_eq!(tabs.active_index(), 1);
        assert_eq!(tabs.active(), &detail);
        tabs.open(output.clone());
        assert_eq!(tabs.active_index(), 1);
        assert_eq!(tabs.len(), 2);

        let text_output = ResourceOutput {
            resource: PortalResourceOutputTarget::StorageAccount(id.clone()),
            format: OutputFormat::Text,
        };
        assert!(tabs.navigate_current(text_output.clone()));
        assert!(!tabs.navigate_current(text_output.clone()));
        assert!(tabs.back());
        assert_eq!(tabs.active(), &output);
        assert!(tabs.forward());
        assert_eq!(tabs.active(), &text_output);
        assert!(tabs.back());

        assert_eq!(tabs.close(0), Some(detail));
        assert!(tabs.has_storage_account(&id));
        assert_eq!(tabs.close(0), Some(output));
        assert!(!tabs.has_storage_account(&id));
        Ok(())
    }
}
