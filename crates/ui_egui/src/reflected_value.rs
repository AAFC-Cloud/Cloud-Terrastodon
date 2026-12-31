use crate::portal_azure_devops_organization_view::PortalAzureDevOpsOrganizationView;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_value_tree::ReflectedValueTree;
use crate::scope_cost::BudgetProgressDisplay;
use crate::scope_cost::CostAmountDisplay;
use crate::scope_role_assignment_principal_link::ScopeRoleAssignmentPrincipalLink;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_azure::AzureActivityLogEventLevel;
use cloud_terrastodon_azure::AzureLocationName;
use cloud_terrastodon_azure::AzureResourceGroupId;
use cloud_terrastodon_azure::AzureStorageAccountBlobContainerId;
use cloud_terrastodon_azure::AzureStorageAccountId;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::EntraApplicationClientId;
use cloud_terrastodon_azure::EntraApplicationObjectId;
use cloud_terrastodon_azure::EntraDirectoryAuditResult;
use cloud_terrastodon_azure::EntraDirectoryObject;
use cloud_terrastodon_azure::EntraGroupId;
use cloud_terrastodon_azure::EntraPrincipalId;
use cloud_terrastodon_azure::EntraServicePrincipalObjectId;
use cloud_terrastodon_azure::EntraUserId;
use cloud_terrastodon_azure::ManagementGroupId;
use cloud_terrastodon_azure::ResourceType;
use cloud_terrastodon_azure::Scope;
use cloud_terrastodon_azure::ScopeImpl;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionQueueStatus;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsServiceEndpointKind;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerName;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerUrl;
use cloud_terrastodon_bmc_helix_types::BmcHelixTicketRecordId;
use cloud_terrastodon_bmc_helix_types::BmcHelixWorkOrderId;
pub(crate) use cloud_terrastodon_ui_shell::reflected_value::ReflectedValue;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;

/// Cloud Terrastodon domain formatting, sorting, navigation, and tree previews
/// extending `cloud_terrastodon_ui_shell::reflected_value::ReflectedValue`.
pub(crate) trait ReflectedValueCloudExt<'a>: Sized {
    fn cloud_table_sort_key(self) -> (Option<i128>, String);

    fn cloud_table_text(self) -> Option<String>;

    fn directory_payload(self) -> ReflectedValue<'a>;

    fn navigation_target(self) -> Option<PortalTabTarget>;

    /// Show the object's fields even when the object also has a short Display label.
    fn show(self, ui: &mut Ui);

    fn show_preview(self, ui: &mut Ui, scroll: ScrollArea, demo_mode: bool);

    /// Present supported identities as links to their other portal views.
    fn show_links(self, ui: &mut Ui, current: &PortalTabTarget) -> Option<PortalTabOpen>;
}

impl<'a> ReflectedValueCloudExt<'a> for ReflectedValue<'a> {
    fn cloud_table_sort_key(self) -> (Option<i128>, String) {
        let Some(value) = self.table_value() else {
            return (None, String::new());
        };
        if let Some(id) = value.get::<AzureDevOpsWorkItemId>() {
            return (Some(i128::from(id.get())), String::new());
        }
        if let Some(cost) = value.get::<CostAmountDisplay>() {
            return (Some(cost.sort_micro_units()), String::new());
        }
        if let Some(progress) = value.get::<BudgetProgressDisplay>() {
            return (progress.sort_basis_points(), String::new());
        }
        let (number, _) = value.table_sort_key();
        if number.is_some() {
            (number, String::new())
        } else {
            (
                None,
                value
                    .cloud_table_text()
                    .map_or_else(String::new, |text| text.to_lowercase()),
            )
        }
    }

    /// Produce a compact cell label without exposing the contents of nested records.
    fn cloud_table_text(self) -> Option<String> {
        let mut value = self.table_value()?;
        for _ in 0..8 {
            if let Some(text) = cloud_domain_text(value) {
                return Some(text);
            }
            if let Some(text) = value.table_text() {
                return Some(text);
            }
            value = if let Ok(record) = value.peek().into_struct() {
                let [field] = record.ty().fields else {
                    return None;
                };
                value.field(field.name)?.table_value()?
            } else {
                return None;
            };
        }
        None
    }

    fn directory_payload(self) -> Self {
        let Some(value) = self.table_value() else {
            return self;
        };
        if value.get::<EntraDirectoryObject>().is_some()
            && let Ok(enumeration) = value.peek().into_enum()
            && let Ok(Some(payload)) = enumeration.field(0)
        {
            return Self::from_peek(payload);
        }
        value
    }

    /// Resolve linkable identities from their Facet types, including in optional
    /// and shared fields. Scalar strings and display names have no route.
    fn navigation_target(self) -> Option<PortalTabTarget> {
        let mut value = self;
        for _ in 0..8 {
            if let Some(id) = value.get::<AzureTenantId>() {
                return Some(PortalTabTarget::AzureTenant(*id));
            }
            if let Some(target) = value.get::<PortalTabTarget>() {
                return Some(target.clone());
            }
            if let Some(organization) = value.get::<AzureDevOpsOrganizationUrl>() {
                return Some(PortalAzureDevOpsOrganizationView::Projects.target(organization));
            }
            if let Some(id) = value.get::<AzureResourceGroupId>() {
                return Some(PortalTabTarget::ResourceGroup(id.clone()));
            }
            if let Some(id) = value.get::<SubscriptionId>() {
                return Some(PortalTabTarget::Subscription(*id));
            }
            if let Some(id) = value.get::<EntraUserId>() {
                return Some(PortalTabTarget::EntraUser(*id));
            }
            if let Some(id) = value.get::<EntraGroupId>() {
                return Some(PortalTabTarget::EntraGroup(*id));
            }
            if let Some(id) = value.get::<EntraPrincipalId>() {
                return match id {
                    EntraPrincipalId::UserId(id) => Some(PortalTabTarget::EntraUser(*id)),
                    EntraPrincipalId::GroupId(id) => Some(PortalTabTarget::EntraGroup(*id)),
                    EntraPrincipalId::ServicePrincipalId(id) => {
                        Some(PortalTabTarget::EntraServicePrincipal(*id))
                    }
                    EntraPrincipalId::Unknown(_) => None,
                };
            }
            if let Some(id) = value.get::<EntraApplicationObjectId>() {
                return Some(PortalTabTarget::EntraAppRegistration(*id));
            }
            if let Some(id) = value.get::<EntraServicePrincipalObjectId>() {
                return Some(PortalTabTarget::EntraServicePrincipal(*id));
            }
            if let Some(link) = value.get::<ScopeRoleAssignmentPrincipalLink>() {
                return Some(link.navigation_target());
            }
            if let Some(id) = value.get::<ManagementGroupId>() {
                return Some(PortalTabTarget::ManagementGroup(id.clone()));
            }
            if let Some(id) = value.get::<AzureStorageAccountId>() {
                return Some(PortalTabTarget::StorageAccount(id.clone()));
            }
            if let Some(id) = value.get::<AzureStorageAccountBlobContainerId>() {
                return Some(PortalTabTarget::StorageContainer(id.clone()));
            }
            if let Some(kind) = value.get::<ResourceType>() {
                return Some(PortalTabTarget::ResourcesOfType(kind.clone()));
            }
            if let Some(scope) = value.get::<ScopeImpl>() {
                if matches!(scope, ScopeImpl::Unknown(id) if !id.starts_with('/') || id.as_str() == "/")
                {
                    return None;
                }
                return Some(PortalTabTarget::from_arm_scope(scope));
            }
            value = if let Ok(option) = value.peek().into_option() {
                Self::from_peek(option.value()?)
            } else if let Ok(pointer) = value.peek().into_pointer() {
                Self::from_peek(pointer.borrow_inner()?)
            } else {
                return None;
            };
        }
        None
    }

    fn show(self, ui: &mut Ui) {
        ReflectedValueTree::show(ui, self.peek(), None);
    }

    fn show_preview(self, ui: &mut Ui, scroll: ScrollArea, demo_mode: bool) {
        ReflectedValueTree::show_preview(ui, self.peek(), scroll, demo_mode);
    }

    fn show_links(self, ui: &mut Ui, current: &PortalTabTarget) -> Option<PortalTabOpen> {
        ReflectedValueTree::show(ui, self.peek(), Some(current))
    }
}

fn cloud_domain_text(value: ReflectedValue<'_>) -> Option<String> {
    if let Some(cost) = value.get::<CostAmountDisplay>() {
        return Some(cost.formatted());
    }
    if let Some(progress) = value.get::<BudgetProgressDisplay>() {
        return Some(progress.formatted());
    }
    if let Some(level) = value.get::<AzureActivityLogEventLevel>() {
        return Some(level.as_str().to_owned());
    }
    if let Some(result) = value.get::<EntraDirectoryAuditResult>() {
        return Some(result.as_str().to_owned());
    }
    if let Some(location) = value.get::<AzureLocationName>() {
        return Some(location.to_string());
    }
    if let Some(id) = value.get::<ScopeImpl>() {
        return Some(id.expanded_form());
    }
    if let Some(id) = value.get::<AzureResourceGroupId>() {
        return Some(id.expanded_form());
    }
    if let Some(id) = value.get::<AzureStorageAccountBlobContainerId>() {
        return Some(id.to_string());
    }
    if let Some(id) = value.get::<SubscriptionId>() {
        return Some(id.expanded_form());
    }
    if let Some(id) = value.get::<AzureTenantId>() {
        return Some(id.to_string());
    }
    if let Some(id) = value.get::<CloudTerrastodonAccountId>() {
        return Some(id.to_string());
    }
    if let Some(id) = value.get::<EntraUserId>() {
        return Some(id.to_string());
    }
    if let Some(id) = value.get::<EntraGroupId>() {
        return Some(id.to_string());
    }
    if let Some(id) = value.get::<EntraPrincipalId>() {
        return Some(id.to_string());
    }
    if let Some(id) = value.get::<EntraApplicationObjectId>() {
        return Some(id.to_string());
    }
    if let Some(id) = value.get::<EntraApplicationClientId>() {
        return Some(id.to_string());
    }
    if let Some(link) = value.get::<ScopeRoleAssignmentPrincipalLink>() {
        return Some(link.identifier());
    }
    if let Some(kind) = value.get::<ResourceType>() {
        return Some(kind.to_string());
    }
    if let Some(kind) = value.get::<AzureDevOpsServiceEndpointKind>() {
        return Some(String::from(kind));
    }
    if let Some(status) = value.get::<AzureDevOpsBuildDefinitionQueueStatus>() {
        return Some(status.to_string());
    }
    if let Some(name) = value.get::<BmcHelixServerName>() {
        return Some(name.to_string());
    }
    if let Some(url) = value.get::<BmcHelixServerUrl>() {
        return Some(url.to_string());
    }
    if let Some(id) = value.get::<BmcHelixWorkOrderId>() {
        return Some(id.to_string());
    }
    if let Some(id) = value.get::<BmcHelixTicketRecordId>() {
        return Some(id.to_string());
    }
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use cloud_terrastodon_app::CliOutput;
    use cloud_terrastodon_auth_types::AzureBearerAuthSource;
    use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
    use cloud_terrastodon_azure::EntraGroup;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use cloud_terrastodon_shell::ShellEntraGroupSelection;
    use cloud_terrastodon_shell::ShellShapeType;
    use cloud_terrastodon_shell::ShellVariables;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::RawInput;
    use eframe::egui::Shape;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    const TENANT: &str = "10000000-0000-4000-8000-000000000001";
    const GROUP: &str = "20000000-0000-4000-8000-000000000002";

    pub(crate) fn selected_entra_group_fixture()
    -> eyre::Result<(AzureBearerAuthenticationSelection, Arc<EntraGroup>)> {
        let account = AzureBearerAuthenticationSelection {
            account_id: "30000000-0000-4000-8000-000000000003".parse()?,
            auth_source: AzureBearerAuthSource::Browser,
            tenant_id: TENANT.parse()?,
        };
        let group = Arc::new(EntraGroup {
            classification: None,
            created_date_time: None,
            creation_options: vec![],
            deleted_date_time: None,
            description: None,
            display_name: "Selected group".parse()?,
            expiration_date_time: None,
            group_types: vec![],
            id: GROUP.parse()?,
            is_assignable_to_role: None,
            mail: Some("example-group@example.invalid".to_owned()),
            mail_enabled: None,
            mail_nickname: None,
            membership_rule: None,
            membership_rule_processing_state: None,
            on_premises_domain_name: None,
            on_premises_last_sync_date_time: None,
            on_premises_net_bios_name: None,
            on_premises_provisioning_errors: vec![],
            on_premises_sam_account_name: None,
            on_premises_security_identifier: None,
            on_premises_sync_enabled: None,
            preferred_data_location: None,
            preferred_language: None,
            proxy_addresses: vec![],
            renewed_date_time: None,
            resource_behavior_options: vec![],
            resource_provisioning_options: vec![],
            security_enabled: true,
            security_identifier: String::new(),
            service_provisioning_errors: vec![],
            theme: None,
            unique_name: None,
            visibility: Some("Private".to_owned()),
        });
        Ok((account, group))
    }

    #[tokio::test]
    async fn renders_projected_tenant_and_expandable_groups() -> eyre::Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut variables = ShellVariables::default();
                let (account, group) = selected_entra_group_fixture()?;
                let demo = ShellEntraGroupSelection::new(account, vec![Arc::clone(&group)])
                    .into_demo_selection();
                let demo_json = facet_json::to_string(&demo)?;
                assert!(!demo_json.contains("Selected group"));
                assert!(!demo_json.contains("example-group@example.invalid"));
                let name = variables.store(CliOutput::facet(ShellEntraGroupSelection::new(
                    account,
                    vec![Arc::clone(&group)],
                )));
                let run = async |pipeline: &str| {
                    format!("var show {name} | {pipeline}")
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook_with_variables(&executor, Some(&variables), true)
                        .await?
                        .invoke_with_variables(&executor, &variables)
                        .await
                };
                let tenant = run("map tenant_id").await?;
                let groups = run("map group_ids").await?;
                let snapshot = run("echo").await?;
                let snapshot = snapshot
                    .peek_facet()
                    .unwrap()
                    .get::<ShellEntraGroupSelection>()?;
                assert_eq!(snapshot.account(), account);
                assert!(Arc::ptr_eq(&snapshot.groups()[0], &group));
                assert_eq!(
                    tenant
                        .peek_facet()
                        .unwrap()
                        .get::<AzureTenantId>()?
                        .to_string(),
                    TENANT
                );
                assert_eq!(
                    groups.peek_facet().unwrap().get::<Vec<EntraGroupId>>()?[0].to_string(),
                    GROUP
                );
                for pipeline in [
                    "select { $0.group_ids | select { echo $_ $0.tenant_id } } | as json",
                    "select { $0.group_ids | reverse | select { echo $_ $0.tenant_id } } | as json",
                ] {
                    let output = run(pipeline).await?;
                    let json = output.render(None, true, executor.cancellation())?.unwrap();
                    assert_eq!(
                        facet_json::from_str::<Vec<String>>(&json)?,
                        [format!("{GROUP} {TENANT}")],
                        "{pipeline}"
                    );
                }
                for (pipeline, expected) in [
                    ("map tenant_id | shape | as json", "AzureTenantId"),
                    ("map group_ids | shape | as json", "Vec<EntraGroupId>"),
                ] {
                    let output = run(pipeline).await?;
                    let json = output.render(None, true, executor.cancellation())?.unwrap();
                    let shapes: Vec<ShellShapeType> = facet_json::from_str(&json)?;
                    assert_eq!(shapes[0].type_name, expected);
                }
                let context = Context::default();
                let draw = |events| {
                    let mut frame = context.run_ui(
                        RawInput {
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            ui.style_mut().animation_time = 0.0;
                            for output in [&tenant, &groups] {
                                ReflectedValue::from_peek(output.peek_facet().unwrap()).show(ui);
                            }
                        },
                    );
                    frame.textures_delta.clear();
                    frame
                };
                let collapsed = draw(Vec::new());
                assert!(collapsed.shapes.iter().any(|clipped| {
                    matches!(&clipped.shape, Shape::Text(text) if text.galley.text() == TENANT)
                }));
                let toggle = collapsed
                    .shapes
                    .iter()
                    .find_map(|clipped| match &clipped.shape {
                        Shape::Text(text) if text.galley.text().ends_with(" (1)") => {
                            Some(text.visual_bounding_rect().center())
                        }
                        _ => None,
                    })
                    .unwrap();
                for pressed in [true, false] {
                    draw(vec![
                        Event::PointerMoved(toggle),
                        Event::PointerButton {
                            pos: toggle,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ]);
                }
                let expanded = draw(Vec::new());
                assert!(expanded.shapes.iter().any(|clipped| {
                    matches!(&clipped.shape, Shape::Text(text) if text.galley.text() == GROUP)
                }));
                Ok(())
            })
            .await
    }

    #[test]
    fn reflected_work_item_ids_sort_numerically() -> eyre::Result<()> {
        let mut ids = [
            AzureDevOpsWorkItemId::new(42)?,
            AzureDevOpsWorkItemId::new(7)?,
        ];
        ids.sort_by_cached_key(|id| ReflectedValue::new(id).cloud_table_sort_key());
        assert_eq!(ids.map(AzureDevOpsWorkItemId::get), [7, 42]);
        Ok(())
    }

    #[test]
    fn reflected_service_connection_type_retains_its_service_value() -> eyre::Result<()> {
        let kind: AzureDevOpsServiceEndpointKind = "github".parse()?;
        assert_eq!(
            ReflectedValue::new(&kind).cloud_table_text().as_deref(),
            Some("github")
        );
        Ok(())
    }

    #[test]
    fn navigation_uses_the_reflected_identity_instead_of_display_text() -> eyre::Result<()> {
        let id = AzureResourceGroupId::try_new(
            "00000000-0000-4000-8000-000000000001",
            "synthetic-group",
        )?;
        let text = id.to_string();
        assert!(ReflectedValue::new(&text).navigation_target().is_none());
        let reflected = Some(ScopeImpl::ResourceGroup(id.clone()));
        assert_eq!(
            ReflectedValue::new(&reflected).navigation_target(),
            Some(PortalTabTarget::ResourceGroup(id))
        );
        Ok(())
    }

    #[test]
    fn application_lookup_uses_object_identity_even_when_client_id_has_the_same_text()
    -> eyre::Result<()> {
        let id = "00000000-0000-4000-8000-000000000001";
        let object: EntraApplicationObjectId = id.parse()?;
        let client: EntraApplicationClientId = id.parse()?;
        assert_eq!(
            ReflectedValue::new(&object).navigation_target(),
            Some(PortalTabTarget::EntraAppRegistration(object))
        );
        let client = ReflectedValue::new(&client);
        assert_eq!(client.cloud_table_text().as_deref(), Some(id));
        assert!(client.navigation_target().is_none());
        Ok(())
    }

    #[test]
    fn tracked_azure_devops_organization_url_renders_actual_url_in_table_text() -> eyre::Result<()>
    {
        let org = cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganization {
            url: "https://dev.azure.com/synthetic".parse()?,
            tenant_id: None,
        };
        let reflected = ReflectedValue::new(&org);
        let url_cell = reflected.column("url").expect("expected url column");
        assert_eq!(
            url_cell.cloud_table_text().as_deref(),
            Some("https://dev.azure.com/synthetic")
        );
        assert!(url_cell.navigation_target().is_some());
        Ok(())
    }
}
