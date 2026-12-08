use super::azure_entra_group_show_lookup::AzureEntraGroupShowLookup;
use super::azure_entra_group_show_lookup_result::AzureEntraGroupShowLookupResult;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliFamilyFuture;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureRoleDefinitionsAndAssignmentsListRequest;
use cloud_terrastodon_azure::EntraDirectoryObject;
use cloud_terrastodon_azure::EntraGroup;
use cloud_terrastodon_azure::EntraGroupGetBatchRequest;
use cloud_terrastodon_azure::EntraGroupId;
use cloud_terrastodon_azure::EntraGroupMembersListRequest;
use cloud_terrastodon_azure::EntraGroupOwnerListRequest;
use cloud_terrastodon_azure::RoleAssignment;
use cloud_terrastodon_azure::RoleDefinition;
use cloud_terrastodon_azure::RoleDefinitionsAndAssignmentsIterTools;
use cloud_terrastodon_azure::Scope;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ConcurrentIteratorExt;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use eyre::WrapErr;
use color_eyre::owo_colors::OwoColorize;
use color_eyre::owo_colors::Stream;
use color_eyre::owo_colors::Style;
use eyre::OptionExt;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use std::collections::HashMap;
use std::io::BufRead;
use std::io::Write;
use std::io::stdin;
use std::sync::Arc;
use tracing::info;

/// Show one or more Entra (Azure AD) groups by id.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraGroupShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Group identifier(s) (UUID). Use '-' to read IDs from stdin (one per line).
    #[facet(figue::named)]
    pub group_id: Vec<String>,

    /// Fetch fresh group details, memberships, ownership, and Azure role assignments.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

#[derive(Debug, Facet)]
struct GroupData {
    group: Arc<EntraGroup>,
    members: Vec<Arc<EntraDirectoryObject>>,
    owners: Vec<Arc<EntraDirectoryObject>>,
    role_assignments: Vec<(RoleAssignment, RoleDefinition)>,
}

/// Transparent to preserve the existing JSON array of group reports.
#[derive(Debug, Facet)]
#[facet(transparent)]
struct GroupShowOutput(Vec<GroupData>);

impl AzureEntraGroupShowArgs {
    pub async fn invoke(&self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let ids = if let [source] = self.group_id.as_slice()
            && source == "-"
        {
            let mut ids = Vec::new();
            for line in stdin().lock().lines() {
                let line = line?;
                let id = line.trim();
                if !id.is_empty() {
                    ids.push(id.parse()?);
                }
            }
            ids
        } else {
            self.explicit_group_ids()?
        };
        self.show_groups(ids, executor).await
    }

    fn explicit_group_ids(&self) -> Result<Vec<EntraGroupId>> {
        self.group_id
            .iter()
            .map(|id| {
                ensure!(
                    id != "-",
                    "Supply group IDs directly when running this command in the shell"
                );
                id.parse()
            })
            .collect()
    }

    async fn show_groups(
        &self,
        ids: Vec<EntraGroupId>,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        if ids.is_empty() {
            bail!("At least one group ID must be provided.");
        }

        let authentication = self.authentication.resolve(executor).await?;
        info!(count = ids.len(), tenant_id = %authentication.tenant_id, "Fetching Entra groups");
        let groups = EntraGroupGetBatchRequest {
            group_ids: ids.iter().copied().collect(),
            authentication,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;

        // Map by id for fast lookup
        let mut map: HashMap<EntraGroupId, Arc<EntraGroup>> =
            groups.into_iter().map(|g| (g.id, g)).collect();

        // Emit each requested group in the order requested
        let mut chosen_groups = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(group) = map.remove(&id) {
                chosen_groups.push(group);
            } else {
                bail!("No group found matching '{}'.", id);
            }
        }

        let work = chosen_groups
            .iter()
            .flat_map(|group| {
                [
                    AzureEntraGroupShowLookup::Members(group.id),
                    AzureEntraGroupShowLookup::Owners(group.id),
                ]
            })
            .chain([AzureEntraGroupShowLookup::RoleAssignments])
            .collect::<Vec<_>>();
        let work_results = work
            .into_iter()
            .map_concurrent(executor, 8.try_into()?, async |child, lookup| {
                // Preserve complete-all behavior: service errors are collected
                // as data, then propagated after every inventory has finished.
                eyre::Ok(match lookup {
                    AzureEntraGroupShowLookup::Members(group_id) => EntraGroupMembersListRequest {
                        group_id: (group_id),
                        authentication,
                    }
                    .execute(&child)
                    .with_invalidation(self.no_cache)
                    .await
                    .map(|members| AzureEntraGroupShowLookupResult::Members { group_id, members }),
                    AzureEntraGroupShowLookup::Owners(group_id) => EntraGroupOwnerListRequest {
                        group_id: (group_id),
                        authentication,
                    }
                    .execute(&child)
                    .with_invalidation(self.no_cache)
                    .await
                    .map(|owners| AzureEntraGroupShowLookupResult::Owners { group_id, owners }),
                    AzureEntraGroupShowLookup::RoleAssignments => {
                        AzureRoleDefinitionsAndAssignmentsListRequest { authentication }
                            .execute(&child)
                            .with_invalidation(self.no_cache)
                            .await
                            .map(AzureEntraGroupShowLookupResult::RoleAssignments)
                    }
                })
            })
            .await?
            .into_iter()
            .collect::<Result<Vec<_>>>()?;
        let mut chosen_group_members = HashMap::with_capacity(chosen_groups.len());
        let mut chosen_group_owners = HashMap::with_capacity(chosen_groups.len());
        let mut rbac = None;
        for result in work_results {
            match result {
                AzureEntraGroupShowLookupResult::Members { group_id, members } => {
                    chosen_group_members.insert(group_id, members);
                }
                AzureEntraGroupShowLookupResult::Owners { group_id, owners } => {
                    chosen_group_owners.insert(group_id, owners);
                }
                AzureEntraGroupShowLookupResult::RoleAssignments(inventory) => {
                    rbac = Some(inventory)
                }
            }
        }
        let rbac = rbac.ok_or_eyre("Failed to fetch role definitions and assignments")?;

        let mut rtn = Vec::with_capacity(chosen_groups.len());
        for group in chosen_groups {
            let members = chosen_group_members
                .remove(&group.id)
                .ok_or_eyre("Missing members for group")?;
            let owners = chosen_group_owners
                .remove(&group.id)
                .ok_or_eyre("Missing owners for group")?;
            let mut group_rbac = Vec::new();
            for (role_assignment, role_definition) in
                rbac.iter_role_assignments().filter_principal(&group.id)
            {
                group_rbac.push((role_assignment.clone(), role_definition.clone()));
            }
            rtn.push(GroupData {
                group,
                members,
                owners,
                role_assignments: group_rbac,
            });
        }

        Ok(CliOutput::facet_with_text(
            GroupShowOutput(rtn),
            GroupShowOutput::write_text,
        ))
    }
}

impl CliCommand for AzureEntraGroupShowArgs {
    fn output_shape(&self) -> &'static Shape {
        GroupShowOutput::SHAPE
    }

    fn prepare<'a>(
        &'a mut self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<ResolvedAuthenticationScope>> {
        Box::pin(async move {
            let ids = self.explicit_group_ids()?;
            ensure!(!ids.is_empty(), "At least one group ID must be provided.");
            self.authentication
                .pin_authentication_scope(executor)
                .await
                .wrap_err("resolving the standalone shell's Azure identity")
                .map(Some)
        })
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move { self.show_groups(self.explicit_group_ids()?, executor).await })
    }

    fn invoke_terminal<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> CliFamilyFuture<'a> {
        Box::pin(self.invoke(executor))
    }
}

cloud_terrastodon_registry::register_thing!(AzureEntraGroupShowArgs);

cloud_terrastodon_app::register_cli_leaf!(
    AzureEntraGroupShowArgs,
    agent_review = {
        ask_by_default: true,
        local_effects: &[],
        requests: &[
            EntraGroupGetBatchRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor(),
            EntraGroupMembersListRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor(),
            EntraGroupOwnerListRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor(),
            AzureRoleDefinitionsAndAssignmentsListRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor(),
        ],
        output_shape: None,
        read_only_usage: None,
    },
);

impl GroupShowOutput {
    fn write_text(&self, writer: &mut dyn Write, cancellation: &CancellationScope) -> Result<()> {
        let header = Style::new().cyan().bold();
        let dimmed = Style::new().dimmed();
        let mail = Style::new().blue().underline();
        let magenta = Style::new().magenta();
        let green = Style::new().green().bold();
        let red = Style::new().red().bold();
        let blue = Style::new().blue().bold();
        let section = Style::new().yellow().bold();
        for group_data in &self.0 {
            cancellation.bail_if_cancelled()?;
            let group = &group_data.group;
            let members = &group_data.members;
            let owners = &group_data.owners;
            let role_assignments = &group_data.role_assignments;

            writeln!(
                writer,
                "{}",
                "────────────────────────────────────────"
                    .if_supports_color(Stream::Stdout, |text| text.style(dimmed))
            )?;
            writeln!(
                writer,
                "{} {}",
                "Group ID:".if_supports_color(Stream::Stdout, |text| text.style(header)),
                group.id
            )?;
            writeln!(
                writer,
                "{} {}",
                "Display Name:".if_supports_color(Stream::Stdout, |text| text.style(header)),
                group
                    .display_name
                    .if_supports_color(Stream::Stdout, |text| text.style(header))
            )?;
            if let Some(desc) = &group.description {
                writeln!(
                    writer,
                    "{} {}",
                    "Description:".if_supports_color(Stream::Stdout, |text| text.style(header)),
                    desc.if_supports_color(Stream::Stdout, |text| text.style(dimmed))
                )?;
            }
            if let Some(created_date) = &group.created_date_time {
                writeln!(
                    writer,
                    "{} {}",
                    "Created DateTime:"
                        .if_supports_color(Stream::Stdout, |text| text.style(header)),
                    created_date.if_supports_color(Stream::Stdout, |date| date.style(dimmed))
                )?;
            }
            if let Some(address) = &group.mail {
                writeln!(
                    writer,
                    "{} {}",
                    "Mail:".if_supports_color(Stream::Stdout, |text| text.style(header)),
                    address.if_supports_color(Stream::Stdout, |text| text.style(mail))
                )?;
            }

            write!(
                writer,
                "{} ",
                "Group Types:".if_supports_color(Stream::Stdout, |text| text.style(header))
            )?;
            if group.group_types.is_empty() {
                writeln!(writer, "None")?;
            } else {
                for (i, group_type) in group.group_types.iter().enumerate() {
                    cancellation.bail_if_cancelled()?;
                    if i > 0 {
                        write!(writer, ", ")?;
                    }
                    write!(
                        writer,
                        "{}",
                        group_type.if_supports_color(Stream::Stdout, |text| text.style(magenta))
                    )?;
                }
                writeln!(writer)?;
            }

            let (security, security_style) = if group.security_enabled {
                ("true", green)
            } else {
                ("false", red)
            };
            writeln!(
                writer,
                "{} {}",
                "Is Security Group:".if_supports_color(Stream::Stdout, |text| text.style(header)),
                security.if_supports_color(Stream::Stdout, |text| text.style(security_style))
            )?;

            writeln!(
                writer,
                "{}",
                format!("Owners ({}):", owners.len())
                    .if_supports_color(Stream::Stdout, |text| text.style(section))
            )?;
            for owner in owners {
                cancellation.bail_if_cancelled()?;
                writeln!(
                    writer,
                    "  - {} ({})",
                    owner
                        .display_name()
                        .unwrap_or("Name unavailable")
                        .if_supports_color(Stream::Stdout, |text| text.style(green)),
                    owner
                        .id()
                        .if_supports_color(Stream::Stdout, |id| id.style(dimmed))
                )?;
            }
            writeln!(
                writer,
                "{}",
                format!("Members ({}):", members.len())
                    .if_supports_color(Stream::Stdout, |text| text.style(section))
            )?;
            for member in members {
                cancellation.bail_if_cancelled()?;
                writeln!(
                    writer,
                    "  - {} ({})",
                    member
                        .display_name()
                        .unwrap_or("Name unavailable")
                        .if_supports_color(Stream::Stdout, |text| text.style(blue)),
                    member
                        .id()
                        .if_supports_color(Stream::Stdout, |id| id.style(dimmed))
                )?;
            }
            writeln!(
                writer,
                "{}",
                format!("Role Assignments ({}):", role_assignments.len())
                    .if_supports_color(Stream::Stdout, |text| text.style(section))
            )?;
            for (role_assignment, role_definition) in role_assignments {
                cancellation.bail_if_cancelled()?;
                writeln!(
                    writer,
                    "  - Role: {}",
                    role_definition
                        .display_name
                        .if_supports_color(Stream::Stdout, |text| text.style(header))
                )?;
                writeln!(
                    writer,
                    "    Scope: {}",
                    role_assignment
                        .scope
                        .expanded_form()
                        .if_supports_color(Stream::Stdout, |scope| scope.style(dimmed))
                )?;
            }
            writeln!(writer)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_app::OutputFormat;
    use cloud_terrastodon_azure::EntraDirectoryObjectUser;
    use cloud_terrastodon_command::CancellationToken;
    use facet_value::Value;

    fn example_report() -> GroupShowOutput {
        let group = facet_json::from_str::<EntraGroup>(
            r#"{
            "id": "11111111-1111-1111-1111-111111111111",
            "displayName": "Synthetic Test Group",
            "description": "Offline fixture",
            "createdDateTime": "2026-01-01T00:00:00Z",
            "mail": "group@example.invalid",
            "creationOptions": [],
            "groupTypes": ["Unified", "DynamicMembership"],
            "onPremisesProvisioningErrors": [],
            "proxyAddresses": [],
            "resourceBehaviorOptions": [],
            "resourceProvisioningOptions": [],
            "securityEnabled": true,
            "securityIdentifier": "synthetic-identifier",
            "serviceProvisioningErrors": []
        }"#,
        )
        .unwrap();
        let member = EntraDirectoryObject::User(EntraDirectoryObjectUser {
            id: "22222222-2222-2222-2222-222222222222".parse().unwrap(),
            display_name: Some("Synthetic Test User".to_owned()),
            user_principal_name: Some("member@example.invalid".parse().unwrap()),
            mail: None,
        });
        let role_assignment = facet_json::from_str::<RoleAssignment>(r#"{
            "id": "/subscriptions/33333333-3333-3333-3333-333333333333/providers/Microsoft.Authorization/roleAssignments/44444444-4444-4444-4444-444444444444",
            "scope": "/subscriptions/33333333-3333-3333-3333-333333333333",
            "role_definition_id": "/providers/Microsoft.Authorization/roleDefinitions/55555555-5555-5555-5555-555555555555",
            "principal_id": "11111111-1111-1111-1111-111111111111"
        }"#).unwrap();
        let role_definition = facet_json::from_str::<RoleDefinition>(r#"{
            "id": "/providers/Microsoft.Authorization/roleDefinitions/55555555-5555-5555-5555-555555555555",
            "display_name": "Synthetic Reader",
            "description": "Offline fixture",
            "assignable_scopes": [],
            "permissions": [],
            "kind": "BuiltInRole"
        }"#).unwrap();
        GroupShowOutput(vec![GroupData {
            group: Arc::new(group),
            members: vec![Arc::new(member.clone())],
            owners: vec![Arc::new(member)],
            role_assignments: vec![(role_assignment, role_definition)],
        }])
    }

    #[test]
    fn group_text_preserves_sections_and_fields() {
        CancellationToken::new()
            .with_scope(|cancellation| {
                let output =
                    CliOutput::facet_with_text(example_report(), GroupShowOutput::write_text);
                let plain = output
                    .render(Some(OutputFormat::Text), false, &cancellation)
                    .unwrap()
                    .unwrap();
                for expected in [
                    "Display Name:",
                    "Synthetic Test Group",
                    "Description:",
                    "Offline fixture",
                    "Mail:",
                    "group@example.invalid",
                    "Group Types:",
                    "Unified",
                    "DynamicMembership",
                    "Is Security Group:",
                    "true",
                    "Owners (1):",
                    "Members (1):",
                    "member@example.invalid",
                    "Role Assignments (1):",
                    "Role:",
                    "Synthetic Reader",
                    "Scope:",
                    "/subscriptions/33333333-3333-3333-3333-333333333333",
                ] {
                    assert!(
                        plain.contains(expected),
                        "missing fixture field: {expected}"
                    );
                }
                eyre::Ok(())
            })
            .unwrap();
    }

    #[test]
    fn limited_information_members_keep_their_identity_without_inventing_names() {
        CancellationToken::new()
            .with_scope(|cancellation| {
                let mut report = example_report();
                report.0[0].members = vec![Arc::new(EntraDirectoryObject::User(
                    EntraDirectoryObjectUser {
                        id: "22222222-2222-2222-2222-222222222222".parse().unwrap(),
                        display_name: None,
                        user_principal_name: None,
                        mail: None,
                    },
                ))];
                let output = CliOutput::facet_with_text(report, GroupShowOutput::write_text);
                let text = output
                    .render(Some(OutputFormat::Text), false, &cancellation)?
                    .unwrap();
                assert!(text.contains("Name unavailable"));
                assert!(text.contains("22222222-2222-2222-2222-222222222222"));
                let json = output
                    .render(Some(OutputFormat::Json), false, &cancellation)?
                    .unwrap();
                let json: Vec<Value> = facet_json::from_str(&json)?;
                let group = json[0].as_object().unwrap();
                let member = group["members"].as_array().unwrap()[0].as_object().unwrap();
                assert!(member.get("displayName").is_none_or(Value::is_null));
                assert!(member.get("userPrincipalName").is_none_or(Value::is_null));
                eyre::Ok(())
            })
            .unwrap();
    }

    #[test]
    fn group_json_preserves_array_schema_principals_and_owned_role_pairs() {
        CancellationToken::new()
            .with_scope(|cancellation| {
                let output =
                    CliOutput::facet_with_text(example_report(), GroupShowOutput::write_text);
                let json = output
                    .render(Some(OutputFormat::Json), true, &cancellation)
                    .unwrap()
                    .unwrap();
                assert!(!json.contains('\x1b'));
                let json: Vec<Value> = facet_json::from_str(&json).unwrap();
                assert_eq!(json.len(), 1);
                let result = json[0].as_object().unwrap();
                let member = result["members"].as_array().unwrap()[0]
                    .as_object()
                    .unwrap();
                let owner = result["owners"].as_array().unwrap()[0].as_object().unwrap();
                let assignment = result["role_assignments"].as_array().unwrap()[0]
                    .as_array()
                    .unwrap();
                assert_eq!(
                    result["group"].as_object().unwrap()["displayName"],
                    Value::from("Synthetic Test Group")
                );
                assert_eq!(
                    member["userPrincipalName"],
                    Value::from("member@example.invalid")
                );
                assert_eq!(owner["@odata.type"], Value::from("#microsoft.graph.user"));
                assert_eq!(assignment.len(), 2);
                assert_eq!(
                    assignment[0].as_object().unwrap()["scope"],
                    Value::from("/subscriptions/33333333-3333-3333-3333-333333333333")
                );
                assert_eq!(
                    assignment[1].as_object().unwrap()["display_name"],
                    Value::from("Synthetic Reader")
                );
                eyre::Ok(())
            })
            .unwrap();
    }
}
