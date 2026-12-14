use crate::portal_azure_devops_organization_view::PortalAzureDevOpsOrganizationView;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_value_tree::ReflectedValueTree;
use crate::scope_role_assignment_principal_link::ScopeRoleAssignmentPrincipalLink;
use crate::stream_arrival::StreamArrival;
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
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use facet::Def;
use facet::DynValueKind;
use facet::Facet;
use facet_reflect::Peek;
use facet_reflect::PeekDynamicValue;
use jiff::Timestamp;

/// A read-only view of a Facet value for inventory columns and object details.
#[derive(Clone, Copy)]
pub(crate) struct ReflectedValue<'a>(Peek<'a, 'static>, Option<&'a StreamArrival>);

impl<'a, T: Facet<'static>> From<&'a T> for ReflectedValue<'a> {
    fn from(value: &'a T) -> Self {
        Self::new(value)
    }
}

impl<'a> ReflectedValue<'a> {
    pub fn new(value: &'a impl Facet<'static>) -> Self {
        Self::from_peek(Peek::new(value))
    }

    pub fn from_peek(value: Peek<'a, 'static>) -> Self {
        Self(value, None)
    }

    pub fn with_arrival(mut self, arrival: Option<&'a StreamArrival>) -> Self {
        self.1 = arrival;
        self
    }

    pub fn arrival_ordinal(self) -> Option<usize> {
        self.1.map(|arrival| arrival.ordinal)
    }

    pub fn field(self, name: &str) -> Option<Self> {
        if let Ok(dynamic) = self.0.into_dynamic_value() {
            return dynamic.object_get(name).map(Self::from_peek);
        }
        let record = self.0.into_struct().ok()?;
        let field = record.ty().fields.iter().find(|field| field.name == name)?;
        if field.is_sensitive() {
            return None;
        }
        record.field_by_name(name).ok().map(Self::from_peek)
    }

    pub fn get<T: Facet<'static>>(self) -> Option<&'a T> {
        self.0.get().ok()
    }

    /// Resolve nested column paths through the same sensitive-field boundary as details.
    pub fn column(self, path: &str) -> Option<Self> {
        let mut value = self;
        if let Some(arrival) = self.1 {
            match path {
                StreamArrival::ORDINAL => return Some(Self::new(&arrival.ordinal)),
                StreamArrival::RECEIVED => return Some(Self::new(&arrival.received_at)),
                _ => {}
            }
        }
        let mut remaining = path;
        while !remaining.is_empty() {
            value = value.table_value()?;
            if let Some(field) = value.field(remaining) {
                return Some(field);
            }
            let (name, rest) = remaining.split_once('.')?;
            if rest.is_empty() {
                return None;
            }
            value = value.field(name)?;
            remaining = rest;
        }
        Some(value)
    }

    pub fn table_sort_key(self) -> (Option<i128>, String) {
        let Some(value) = self.table_value() else {
            return (None, String::new());
        };
        let number = value
            .get::<usize>()
            .map(|&number| number as i128)
            .or_else(|| value.get::<u64>().map(|&number| i128::from(number)))
            .or_else(|| value.get::<u32>().map(|&number| i128::from(number)))
            .or_else(|| value.get::<i64>().map(|&number| i128::from(number)))
            .or_else(|| value.get::<i32>().map(|&number| i128::from(number)))
            .or_else(|| {
                value
                    .get::<Timestamp>()
                    .map(|timestamp| timestamp.as_nanosecond())
            })
            .or_else(|| {
                value
                    .get::<AzureDevOpsWorkItemId>()
                    .map(|id| i128::from(id.get()))
            })
            .or_else(|| {
                let dynamic = value.dynamic()?;
                dynamic
                    .as_i64()
                    .map(i128::from)
                    .or_else(|| dynamic.as_u64().map(i128::from))
                    .or_else(|| dynamic.array_len().map(|len| len as i128))
            });
        if number.is_some() {
            (number, String::new())
        } else {
            (
                None,
                value
                    .table_text()
                    .map_or_else(String::new, |text| text.to_lowercase()),
            )
        }
    }

    /// Produce a compact cell label without exposing the contents of nested records.
    pub fn table_text(self) -> Option<String> {
        let mut value = self.table_value()?;
        for _ in 0..8 {
            if let Ok(dynamic) = value.0.into_dynamic_value() {
                return match dynamic.kind() {
                    DynValueKind::String => dynamic.as_str().map(str::to_owned),
                    DynValueKind::Bool => dynamic.as_bool().map(|value| value.to_string()),
                    DynValueKind::Number => facet_json::peek_to_string(dynamic.peek()).ok(),
                    _ => None,
                };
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
            if let Some(timestamp) = value.get::<Timestamp>() {
                return Some(timestamp.to_string());
            }
            if matches!(value.0.shape().def, Def::Scalar) && value.0.shape().vtable.has_display() {
                return Some(value.0.to_string());
            }
            if let Some(text) = Self::scalar_proxy_text(value.0) {
                return Some(text);
            }
            value = if let Ok(record) = value.0.into_struct() {
                let [field] = record.ty().fields else {
                    return None;
                };
                value.field(field.name)?.table_value()?
            } else if let Ok(enumeration) = value.0.into_enum() {
                let variant = enumeration.active_variant().ok()?;
                return variant
                    .data
                    .fields
                    .is_empty()
                    .then(|| variant.name.to_owned());
            } else {
                return None;
            };
        }
        None
    }

    /// Convert a type with a scalar Facet proxy (such as `#[facet(proxy = String)]`)
    /// to its wire display text without exposing internal representation fields.
    pub(crate) fn scalar_proxy_text(value: Peek<'_, 'static>) -> Option<String> {
        let proxy = value.shape().effective_proxy(Some("json"))?;
        if !matches!(proxy.shape.def, Def::Scalar) {
            return None;
        }
        let proxied = value
            .custom_serialization_from_shape_with_format(Some("json"))
            .ok()??;
        proxied.with_peek(|peek| {
            peek.shape()
                .vtable
                .has_display()
                .then(|| peek.to_string())
        })
    }

    pub(crate) fn table_value(self) -> Option<Self> {
        let mut value = self;
        for _ in 0..8 {
            value = if let Ok(option) = value.0.into_option() {
                Self::from_peek(option.value()?)
            } else if let Ok(pointer) = value.0.into_pointer() {
                Self::from_peek(pointer.borrow_inner()?)
            } else {
                return Some(value);
            };
        }
        None
    }

    pub(crate) fn dynamic(self) -> Option<PeekDynamicValue<'a, 'static>> {
        self.table_value()?.0.into_dynamic_value().ok()
    }

    pub(crate) fn directory_payload(self) -> Self {
        let Some(value) = self.table_value() else {
            return self;
        };
        if value.get::<EntraDirectoryObject>().is_some()
            && let Ok(enumeration) = value.0.into_enum()
            && let Ok(Some(payload)) = enumeration.field(0)
        {
            return Self::from_peek(payload);
        }
        value
    }

    /// Summarize a compound value without serializing its contents into a cell.
    pub(crate) fn table_compound_summary(self) -> Option<String> {
        let value = self.table_value()?.0;
        if let Ok(dynamic) = value.into_dynamic_value() {
            return dynamic
                .array_len()
                .map(|len| format!("{len} items"))
                .or_else(|| dynamic.object_len().map(|len| format!("{len} fields")));
        }
        if let Ok(map) = value.into_map() {
            return Some(format!("{} entries", map.len()));
        }
        if let Ok(list) = value.into_list_like() {
            return Some(format!("{} items", list.len()));
        }
        value.into_struct().ok()?;
        Some(value.shape().effective_name().to_owned())
    }

    /// Resolve linkable identities from their Facet types, including in optional
    /// and shared fields. Scalar strings and display names have no route.
    pub fn navigation_target(self) -> Option<PortalTabTarget> {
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
            value = if let Ok(option) = value.0.into_option() {
                Self::from_peek(option.value()?)
            } else if let Ok(pointer) = value.0.into_pointer() {
                Self::from_peek(pointer.borrow_inner()?)
            } else {
                return None;
            };
        }
        None
    }

    /// Show the object's fields even when the object also has a short Display label.
    pub fn show(self, ui: &mut Ui) {
        ReflectedValueTree::show(ui, self.0, None);
    }

    pub fn show_preview(self, ui: &mut Ui, scroll: ScrollArea, demo_mode: bool) {
        ReflectedValueTree::show_preview(ui, self.0, scroll, demo_mode);
    }

    /// Present supported identities as links to their other portal views.
    pub fn show_links(self, ui: &mut Ui, current: &PortalTabTarget) -> Option<PortalTabOpen> {
        ReflectedValueTree::show(ui, self.0, Some(current))
    }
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

    #[derive(Facet)]
    struct ProtectedRecord {
        label: String,
        #[facet(sensitive)]
        credential: String,
    }

    #[test]
    fn inventory_projection_cannot_read_a_sensitive_field() {
        let record = ProtectedRecord {
            label: "Synthetic record".to_owned(),
            credential: "synthetic-secret".to_owned(),
        };
        let value = ReflectedValue::new(&record);
        assert_eq!(
            value
                .field("label")
                .and_then(ReflectedValue::get::<String>)
                .map(String::as_str),
            Some("Synthetic record")
        );
        assert!(value.field("credential").is_none());
        let optional = Some(record);
        let value = ReflectedValue::new(&optional);
        assert!(value.column("credential").is_none());
        assert_eq!(
            value
                .column("label")
                .and_then(ReflectedValue::table_text)
                .as_deref(),
            Some("Synthetic record")
        );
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
    fn reflected_inventory_counts_sort_numerically() {
        let mut counts = [10usize, 2, 100, 21, 0];
        counts.sort_by_cached_key(|value| ReflectedValue::new(value).table_sort_key());
        assert_eq!(counts, [0, 2, 10, 21, 100]);
    }

    #[test]
    fn reflected_work_item_ids_sort_numerically() -> eyre::Result<()> {
        let mut ids = [
            AzureDevOpsWorkItemId::new(42)?,
            AzureDevOpsWorkItemId::new(7)?,
        ];
        ids.sort_by_cached_key(|id| ReflectedValue::new(id).table_sort_key());
        assert_eq!(ids.map(AzureDevOpsWorkItemId::get), [7, 42]);
        Ok(())
    }

    #[test]
    fn reflected_service_connection_type_retains_its_service_value() -> eyre::Result<()> {
        let kind: AzureDevOpsServiceEndpointKind = "github".parse()?;
        assert_eq!(
            ReflectedValue::new(&kind).table_text().as_deref(),
            Some("github")
        );
        Ok(())
    }

    #[test]
    fn navigation_uses_the_reflected_identity_instead_of_display_text() -> eyre::Result<()> {
        let id = AzureResourceGroupId::try_new(
            "00000000-0000-0000-0000-000000000001",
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
        let id = "00000000-0000-0000-0000-000000000001";
        let object: EntraApplicationObjectId = id.parse()?;
        let client: EntraApplicationClientId = id.parse()?;
        assert_eq!(
            ReflectedValue::new(&object).navigation_target(),
            Some(PortalTabTarget::EntraAppRegistration(object))
        );
        let client = ReflectedValue::new(&client);
        assert_eq!(client.table_text().as_deref(), Some(id));
        assert!(client.navigation_target().is_none());
        Ok(())
    }

    #[test]
    fn tracked_azure_devops_organization_url_renders_actual_url_in_table_text() -> eyre::Result<()> {
        let org = cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganization {
            url: "https://dev.azure.com/synthetic".parse()?,
            tenant_id: None,
        };
        let reflected = ReflectedValue::new(&org);
        let url_cell = reflected.column("url").expect("expected url column");
        assert_eq!(
            url_cell.table_text().as_deref(),
            Some("https://dev.azure.com/synthetic")
        );
        assert!(url_cell.navigation_target().is_some());
        Ok(())
    }
}
