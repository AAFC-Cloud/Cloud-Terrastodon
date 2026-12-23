use super::AzureDevOpsWorkItemCopyOutput;
use super::AzureDevOpsWorkItemCopySubspace;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemCopyJournal;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemCopyOptions;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemCopyPlanRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemCopyRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use jiff::Timestamp;
use std::borrow::Cow;
use std::path::PathBuf;
use tracing::error;

/// Copy writable fields and hierarchy. Comments/history and attachment binaries
/// are omitted and reported in the plan. External links are opt-in.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemCopyArgs {
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Work item ID.
    #[facet(figue::positional)]
    pub id: AzureDevOpsWorkItemId,
    /// Recursively copy Child relations, creating each parent first.
    #[facet(figue::named, default)]
    pub deep: bool,
    /// Comma-separated ceiling on source IDs that discovery may read.
    #[facet(figue::named)]
    pub allowed_ids: Option<String>,
    /// Replacement title for the copied root.
    #[facet(figue::named)]
    pub title: Option<String>,
    /// Preserve the root's existing parent link.
    #[facet(figue::named, default)]
    pub keep_parent: bool,
    /// Preserve links outside the copied subtree (except attachments).
    #[facet(figue::named, default)]
    pub keep_external_relations: bool,
    /// Source snapshot timestamp; defaults to the current UTC time.
    #[facet(figue::named)]
    pub as_of: Option<Timestamp>,
    /// Print the complete plan without any writes.
    #[facet(figue::named, default)]
    pub dry_run: bool,
    /// Progress journal path. Defaults to a unique file in the current directory.
    #[facet(figue::named)]
    pub journal: Option<PathBuf>,
    /// Resume the saved plan in --journal. Uncertain writes require reconciliation.
    #[facet(figue::named, default)]
    pub resume: bool,
    /// Suppress notifications for newly created items and links.
    #[facet(figue::named, default)]
    pub suppress_notifications: bool,
}

impl Operation for AzureDevOpsWorkItemCopyArgs {
    type Subspace = AzureDevOpsWorkItemCopySubspace;
    type Output = AzureDevOpsWorkItemCopyOutput;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        if self.dry_run {
            AzureDevOpsWorkItemCopySubspace::DryRun
        } else if self.resume {
            AzureDevOpsWorkItemCopySubspace::Resume
        } else {
            AzureDevOpsWorkItemCopySubspace::Copy
        }
    }

    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec {
        match subspace {
            AzureDevOpsWorkItemCopySubspace::DryRun => ActionSubspaceSpec::new(
                &[],
                [action_subspace_ref::<
                    AzureDevOpsWorkItemCopyPlanRequest<'static>,
                >(SingleActionSubspace::Default)],
            ),
            AzureDevOpsWorkItemCopySubspace::Copy => ActionSubspaceSpec::new(
                &[],
                [
                    action_subspace_ref::<AzureDevOpsWorkItemCopyPlanRequest<'static>>(
                        SingleActionSubspace::Default,
                    ),
                    action_subspace_ref::<AzureDevOpsWorkItemCopyRequest<'static>>(
                        SingleActionSubspace::Default,
                    ),
                ],
            ),
            AzureDevOpsWorkItemCopySubspace::Resume => ActionSubspaceSpec::new(
                &[Effect::Read],
                [
                    action_subspace_ref::<AzureDevOpsWorkItemCopyRequest<'static>>(
                        SingleActionSubspace::Default,
                    ),
                ],
            ),
        }
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            !self.resume || (self.journal.is_some() && !self.dry_run),
            "Resume requires --journal and cannot be combined with --dry-run"
        );
        ensure!(
            !self.resume
                || (self.title.is_none()
                    && self.as_of.is_none()
                    && self.allowed_ids.is_none()
                    && !self.keep_parent
                    && !self.keep_external_relations
                    && !self.deep),
            "Resume uses the saved plan; omit discovery and copy-policy options"
        );
        Ok(())
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let options = AzureDevOpsWorkItemCopyOptions {
                deep: self.deep,
                allowed_ids: self
                    .allowed_ids
                    .map(|ids| ids.split(',').map(|id| id.trim().parse()).collect())
                    .transpose()?
                    .unwrap_or_default(),
                title: self.title,
                keep_parent: self.keep_parent,
                keep_external_relations: self.keep_external_relations,
                as_of: self.as_of,
            };
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            let plan = if self.resume {
                let journal = AzureDevOpsWorkItemCopyJournal::load(
                    self.journal
                        .as_deref()
                        .ok_or_else(|| eyre::eyre!("Missing journal"))?,
                )?;
                ensure!(
                    journal.plan.root == self.id,
                    "Journal belongs to a different root item"
                );
                journal.plan
            } else {
                AzureDevOpsWorkItemCopyPlanRequest {
                    org_url: Cow::Borrowed(&self.organization),
                    project: self.project.clone(),
                    auth_selection,
                    root: self.id,
                    options,
                }
                .execute(&executor)
                .await?
            };
            if self.dry_run {
                return Ok(AzureDevOpsWorkItemCopyOutput::Plan(plan));
            }
            let journal_path = self.journal.unwrap_or_else(|| {
                PathBuf::from(format!("work-item-copy-{}.json", uuid::Uuid::new_v4()))
            });
            error!(journal = %journal_path.display(), "Copy progress journal");
            let result = AzureDevOpsWorkItemCopyRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: self.project,
                auth_selection,
                plan,
                journal_path,
                resume: self.resume,
                suppress_notifications: self.suppress_notifications,
            }
            .execute(&executor)
            .await?;
            Ok(AzureDevOpsWorkItemCopyOutput::Journal(result))
        })
    }
}

impl AzureDevOpsWorkItemCopyArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.execute(executor).await? {
            AzureDevOpsWorkItemCopyOutput::Plan(plan) => Ok(CliOutput::facet(plan)),
            AzureDevOpsWorkItemCopyOutput::Journal(journal) => Ok(CliOutput::facet(journal)),
        }
    }
}

async fn prepare_azure_devops_work_item_copy(
    args: &mut AzureDevOpsWorkItemCopyArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemCopyArgs);
cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemCopyArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemCopyArgs,
    prepare_azure_devops_work_item_copy
);
