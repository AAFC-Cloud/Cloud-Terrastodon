use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraPrincipalCollection;
use cloud_terrastodon_azure::EntraPrincipalId;
use cloud_terrastodon_azure::EntraPrincipalListRequest;
use cloud_terrastodon_command::CommandBuilder;
use cloud_terrastodon_command::CommandKind;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_hcl::TerraformChangeAction;
use cloud_terrastodon_hcl::TerraformPlan;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::ContextCompat;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
#[allow(
    clippy::disallowed_types,
    reason = "Terraform plan values use hcl_types' raw representation to avoid an azure_types dependency cycle."
)]
use facet_json::RawJson;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::fs;
use tracing::info;

/// Show a Terraform plan or plan JSON as a parsed `TerraformPlan`.
#[derive(Facet, Debug, Clone)]
pub struct TerraformShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Path to a Terraform plan (.tfplan) or a JSON plan file (.json)
    #[facet(figue::positional)]
    pub plan_file: PathBuf,
}

impl Operation for TerraformShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = ();
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::new(
            &[Effect::Read],
            [action_subspace_ref::<EntraPrincipalListRequest>(
                SingleActionSubspace::Default,
            )],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            // Determine whether the given file is JSON
            let is_json = self.plan_file.extension().and_then(|s| s.to_str()) == Some("json");

            let plan: TerraformPlan = if is_json {
                let content = fs::read_to_string(&self.plan_file).await?;
                facet_json::from_str(&content)?
            } else {
                let path_str = self
                    .plan_file
                    .to_str()
                    .wrap_err("Plan file path is not valid UTF-8")?;
                let mut cmd = CommandBuilder::new(CommandKind::Terraform);
                cmd.cancellation_safe();
                cmd.should_announce(true);
                cmd.args(["show", "--json", path_str]);
                cmd.run::<TerraformPlan>(executor.cancellation()).await?
            };

            let mut cached_principals: Option<Arc<EntraPrincipalCollection>> = None;

            // Identify the resource changes for azuread_group
            for change in plan
                .resource_changes
                .iter()
                .filter(|rc| rc.r#type == "azuread_group")
                .filter(|rc| rc.change.actions != [TerraformChangeAction::NoOp])
            {
                let (before_members, before_owners) =
                    extract_members_and_owners(change.change.before.as_ref())?;
                let (after_members, after_owners) =
                    extract_members_and_owners(change.change.after.as_ref())?;
                let added_members = after_members
                    .difference(&before_members)
                    .cloned()
                    .collect::<HashSet<_>>();
                let removed_members = before_members
                    .difference(&after_members)
                    .cloned()
                    .collect::<HashSet<_>>();
                let added_owners = after_owners
                    .difference(&before_owners)
                    .cloned()
                    .collect::<HashSet<_>>();
                let removed_owners = before_owners
                    .difference(&after_owners)
                    .cloned()
                    .collect::<HashSet<_>>();
                if !added_members.is_empty()
                    || !removed_members.is_empty()
                    || !added_owners.is_empty()
                    || !removed_owners.is_empty()
                {
                    // Resolve display names (lazily cached for this invocation)
                    let principals = match &cached_principals {
                        Some(cached) => Arc::clone(cached),
                        None => {
                            let fetched = EntraPrincipalListRequest { authentication }
                                .execute(&executor)
                                .await?;
                            cached_principals = Some(Arc::clone(&fetched));
                            fetched
                        }
                    };

                    let added_members_display_names = added_members
                        .iter()
                        .map(|id| {
                            principals
                                .get(id)
                                .map(|p| p.name().to_string())
                                .unwrap_or_else(|| id.to_string())
                        })
                        .collect::<Vec<_>>();

                    let removed_members_display_names = removed_members
                        .iter()
                        .map(|id| {
                            principals
                                .get(id)
                                .map(|p| p.name().to_string())
                                .unwrap_or_else(|| id.to_string())
                        })
                        .collect::<Vec<_>>();

                    let added_owners_display_names = added_owners
                        .iter()
                        .map(|id| {
                            principals
                                .get(id)
                                .map(|p| p.name().to_string())
                                .unwrap_or_else(|| id.to_string())
                        })
                        .collect::<Vec<_>>();

                    let removed_owners_display_names = removed_owners
                        .iter()
                        .map(|id| {
                            principals
                                .get(id)
                                .map(|p| p.name().to_string())
                                .unwrap_or_else(|| id.to_string())
                        })
                        .collect::<Vec<_>>();

                    info!(
                        change.address,
                        ?added_members,
                        ?removed_members,
                        ?added_owners,
                        ?removed_owners,
                        ?added_members_display_names,
                        ?removed_members_display_names,
                        ?added_owners_display_names,
                        ?removed_owners_display_names,
                        "azuread_group membership/ownership changes detected",
                    )
                }
            }

            Ok(())
        })
    }
}

impl TerraformShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<()> {
        self.execute(executor).await
    }
}

async fn prepare_terraform_show(
    args: &mut TerraformShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(TerraformShowArgs);
cloud_terrastodon_registry::register_operation!(
    TerraformShowArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(TerraformShowArgs, prepare_terraform_show);

#[allow(
    clippy::disallowed_types,
    reason = "This decoder consumes the raw provider-dependent values exposed by hcl_types."
)]
fn extract_members_and_owners(
    azuread_group_data: Option<&RawJson<'static>>,
) -> Result<(HashSet<EntraPrincipalId>, HashSet<EntraPrincipalId>), eyre::Error> {
    #[derive(Facet)]
    struct AzureAdGroupMembersAndOwners {
        members: Vec<EntraPrincipalId>,
        owners: Vec<EntraPrincipalId>,
    }

    Ok(match azuread_group_data {
        None => (HashSet::new(), HashSet::new()),
        Some(group_data) => {
            let group_data =
                facet_json::from_str::<AzureAdGroupMembersAndOwners>(group_data.as_str())?;
            (
                group_data.members.into_iter().collect(),
                group_data.owners.into_iter().collect(),
            )
        }
    })
}
