use crate::icons::page_icon;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_azure::AzureResourceGroupId;
use cloud_terrastodon_azure::AzureStorageAccountId;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::ManagementGroupId;
use cloud_terrastodon_azure::Scope;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_azure::SubscriptionName;
use eframe::egui::Id;
use eframe::egui::Image;
use eframe::egui::Label;
use eframe::egui::Sense;
use eframe::egui::TextWrapMode;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use facet::Facet;

/// Compact links for registered Facet shapes, with an alternate plain-text view.
pub(crate) struct ReflectedShapeRenderer {
    matches: fn(ReflectedValue<'_>) -> bool,
    compact: fn(ReflectedValue<'_>) -> Option<String>,
    expanded: fn(ReflectedValue<'_>) -> Option<String>,
    target: fn(ReflectedValue<'_>, ReflectedValue<'_>) -> Option<PortalTabTarget>,
    icon: PortalPage,
    expanded_label: &'static str,
}

impl ReflectedShapeRenderer {
    const REGISTERED: &[Self] = &[
        Self {
            matches: Self::matches_type::<AzureResourceGroupId>,
            compact: |value| {
                Some(
                    value
                        .get::<AzureResourceGroupId>()?
                        .resource_group_name
                        .to_string(),
                )
            },
            expanded: |value| Some(value.get::<AzureResourceGroupId>()?.expanded_form()),
            target: |_, value| value.navigation_target(),
            icon: PortalPage::ResourceGroups,
            expanded_label: "Full resource ID",
        },
        Self {
            matches: Self::matches_type::<AzureStorageAccountId>,
            compact: |value| {
                Some(
                    value
                        .get::<AzureStorageAccountId>()?
                        .storage_account_name
                        .to_string(),
                )
            },
            expanded: |value| Some(value.get::<AzureStorageAccountId>()?.expanded_form()),
            target: |_, value| value.navigation_target(),
            icon: PortalPage::StorageAccounts,
            expanded_label: "Full resource ID",
        },
        Self {
            matches: Self::matches_type::<SubscriptionId>,
            compact: |value| Some(value.get::<SubscriptionId>()?.to_string()),
            expanded: |value| Some(value.get::<SubscriptionId>()?.expanded_form()),
            target: |_, value| value.navigation_target(),
            icon: PortalPage::Subscriptions,
            expanded_label: "Full resource ID",
        },
        Self {
            matches: Self::matches_type::<SubscriptionName>,
            compact: |value| Some(value.get::<SubscriptionName>()?.to_string()),
            expanded: |value| Some(value.get::<SubscriptionName>()?.to_string()),
            target: |row, _| {
                Some(Self::subscription_id(row).map_or(
                    PortalTabTarget::Page(PortalPage::Subscriptions),
                    PortalTabTarget::Subscription,
                ))
            },
            icon: PortalPage::Subscriptions,
            expanded_label: "Plain name",
        },
        Self {
            matches: Self::matches_type::<ManagementGroupId>,
            compact: |value| Some(value.get::<ManagementGroupId>()?.name().to_owned()),
            expanded: |value| Some(value.get::<ManagementGroupId>()?.expanded_form()),
            target: |_, value| value.navigation_target(),
            icon: PortalPage::ManagementGroups,
            expanded_label: "Full resource ID",
        },
        Self {
            matches: Self::matches_type::<AzureTenantId>,
            compact: |value| Some(value.get::<AzureTenantId>()?.to_string()),
            expanded: |value| Some(value.get::<AzureTenantId>()?.to_string()),
            target: |_, value| {
                let tenant = value.get::<AzureTenantId>()?;
                // The tenant root management group has the tenant ID as its name.
                // https://learn.microsoft.com/en-us/azure/governance/management-groups/overview#root-management-group-for-each-directory
                Some(PortalTabTarget::ManagementGroup(
                    ManagementGroupId::from_name(&tenant.to_string()),
                ))
            },
            icon: PortalPage::ManagementGroups,
            expanded_label: "Plain tenant ID",
        },
    ];

    pub fn for_value(value: ReflectedValue<'_>) -> Option<&'static Self> {
        let value = value.table_value()?;
        Self::REGISTERED
            .iter()
            .find(|renderer| (renderer.matches)(value))
    }

    pub fn label(&self, value: ReflectedValue<'_>) -> Option<String> {
        (self.compact)(value.table_value()?)
    }

    pub fn expanded_text(&self, value: ReflectedValue<'_>) -> Option<String> {
        (self.expanded)(value.table_value()?)
    }

    pub fn show(
        &self,
        ui: &mut Ui,
        cell_id: Id,
        row: ReflectedValue<'_>,
        cell: ReflectedValue<'_>,
    ) -> Option<PortalTabOpen> {
        let value = cell.table_value()?;
        let full_text = self.expanded_text(value)?;
        let preference = cell_id.with("expanded-representation");
        let expanded = ui
            .data(|data| data.get_temp::<bool>(preference))
            .unwrap_or(false);
        let response = if expanded {
            ui.add(Label::new(&full_text).truncate().sense(Sense::click()))
        } else {
            ui.horizontal(|ui| {
                ui.add(Image::new(page_icon(self.icon)).fit_to_exact_size(Vec2::splat(16.0)));
                ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                ui.link(self.label(value).unwrap_or_else(|| full_text.clone()))
            })
            .inner
        }
        .tooltip_above(&full_text);
        let link = || {
            let target = (self.target)(row, value)?;
            let tenant_id = value.get::<AzureTenantId>().copied().or_else(|| {
                row.column("tenant_id")?
                    .table_value()?
                    .get::<AzureTenantId>()
                    .copied()
            });
            let subscription_search = (target == PortalTabTarget::Page(PortalPage::Subscriptions))
                .then(|| value.get::<SubscriptionName>().cloned())
                .flatten();
            Some(PortalTabOpen::AzureLink {
                target,
                background: false,
                tenant_id,
                subscription_search,
            })
        };
        response.context_menu(|ui| {
            if let Some(open) = link() {
                open.favorite_menu(ui);
            }
            if ui.selectable_label(!expanded, "Linked value").clicked() {
                ui.data_mut(|data| data.remove::<bool>(preference));
                ui.close();
            }
            if ui.selectable_label(expanded, self.expanded_label).clicked() {
                ui.data_mut(|data| data.insert_temp(preference, true));
                ui.close();
            }
            ui.separator();
            if ui.button("Copy full value").clicked() {
                ui.ctx().copy_text(full_text);
                ui.close();
            }
        });
        if expanded {
            return None;
        }
        PortalTabOpen::from_link_response(&response, link)
    }

    fn matches_type<T: Facet<'static>>(value: ReflectedValue<'_>) -> bool {
        value.get::<T>().is_some()
    }

    fn subscription_id(row: ReflectedValue<'_>) -> Option<SubscriptionId> {
        [
            "subscription_id",
            "id",
            "id.subscription_id",
            "id.resource_group_id.subscription_id",
        ]
        .into_iter()
        .find_map(|path| {
            row.column(path)?
                .table_value()?
                .get::<SubscriptionId>()
                .copied()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Facet)]
    struct GroupRow {
        id: AzureResourceGroupId,
        subscription_name: SubscriptionName,
    }

    #[test]
    fn subscription_name_can_link_through_a_typed_parent_id() -> eyre::Result<()> {
        let expanded = "/subscriptions/00000000-0000-0000-0000-000000000001/resourceGroups/example";
        let group = GroupRow {
            id: expanded.parse()?,
            subscription_name: "Example".parse()?,
        };
        let row = ReflectedValue::new(&group);
        let id = row.column("id").unwrap();
        let name = row.column("subscription_name").unwrap();
        let id_renderer = ReflectedShapeRenderer::for_value(id).unwrap();
        assert_eq!(id_renderer.label(id).as_deref(), Some("example"));
        assert_eq!(id_renderer.expanded_text(id).as_deref(), Some(expanded));

        let name_renderer = ReflectedShapeRenderer::for_value(name).unwrap();
        assert_eq!(
            (name_renderer.target)(row, name),
            Some(PortalTabTarget::Subscription(group.id.subscription_id)),
        );
        assert_eq!(
            (name_renderer.target)(name, name),
            Some(PortalTabTarget::Page(PortalPage::Subscriptions)),
        );
        Ok(())
    }
}
