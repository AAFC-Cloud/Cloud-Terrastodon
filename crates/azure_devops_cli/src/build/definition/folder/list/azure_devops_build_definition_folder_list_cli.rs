use super::AzureDevOpsBuildDefinitionFolderListEntry;
use crate::build::output;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionReference;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildFolder;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildFolderListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildFolderPathArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use color_eyre::owo_colors::OwoColorize;
use color_eyre::owo_colors::Stream;
use color_eyre::owo_colors::Style;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::Write;
use std::sync::Arc;

/// List build definition folders and their definitions, including empty folders.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildDefinitionFolderListArgs {
    /// Organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Refresh cached folders and definitions before listing them.
    #[facet(
        figue::named,
        figue::alias = "skip-cache",
        figue::alias = "clean",
        default = false
    )]
    pub no_cache: bool,
    /// Starting folder path. Defaults to all project folders.
    #[facet(figue::named)]
    pub path: Option<AzureDevOpsBuildFolderPathArgument>,
}

impl Operation for AzureDevOpsBuildDefinitionFolderListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureDevOpsBuildDefinitionFolderListEntry>;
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
            &[],
            [
                action_subspace_ref::<AzureDevOpsBuildFolderListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureDevOpsBuildDefinitionListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let path = self.path.map(AzureDevOpsBuildFolderPathArgument::into_path);
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            let folders = AzureDevOpsBuildFolderListRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: (self.project.clone()),
                auth_selection,
                path: (path),
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await?;
            // Join the complete project inventory locally, rather than relying on
            // a definition path filter to include every returned child folder.
            let definitions = AzureDevOpsBuildDefinitionListRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: (self.project),
                auth_selection,
                name: (None),
                path: (None),
                include_latest_builds: false,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await?;
            Ok(group_folders(folders, definitions))
        })
    }
}

impl AzureDevOpsBuildDefinitionFolderListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_text(
            self.execute(executor).await?,
            write_folders,
        ))
    }
}

async fn prepare_build_definition_folder_list(
    args: &mut AzureDevOpsBuildDefinitionFolderListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionFolderListArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsBuildDefinitionFolderListArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsBuildDefinitionFolderListArgs,
    prepare_build_definition_folder_list
);

cloud_terrastodon_app::register_cli_text_formatter!(
    AzureDevOpsBuildDefinitionFolderListArgs,
    Vec<AzureDevOpsBuildDefinitionFolderListEntry>,
    write_folders
);

fn group_folders(
    folders: Vec<Arc<AzureDevOpsBuildFolder>>,
    definitions: Vec<Arc<AzureDevOpsBuildDefinitionReference>>,
) -> Vec<AzureDevOpsBuildDefinitionFolderListEntry> {
    let mut definitions_by_path = BTreeMap::<_, Vec<_>>::new();
    for definition in definitions {
        definitions_by_path
            .entry(definition.path.case_insensitive_key())
            .or_default()
            .push(definition);
    }
    folders
        .into_iter()
        .map(|folder| {
            let definitions = definitions_by_path
                .get(&folder.path.case_insensitive_key())
                .cloned()
                .unwrap_or_default();
            AzureDevOpsBuildDefinitionFolderListEntry {
                folder,
                definitions,
            }
        })
        .collect()
}

#[allow(clippy::ptr_arg)]
fn write_folders(
    folders: &Vec<AzureDevOpsBuildDefinitionFolderListEntry>,
    writer: &mut dyn Write,
    cancellation: &CancellationScope,
) -> Result<()> {
    if folders.is_empty() {
        writeln!(writer, "No build definition folders found.")?;
        return Ok(());
    }
    writeln!(
        writer,
        "{} ({})",
        "Build definition folders".if_supports_color(Stream::Stdout, |text| text
            .style(Style::new().cyan().bold())),
        folders.len()
    )?;
    for folder in folders {
        cancellation.bail_if_cancelled()?;
        let count = folder.definitions.len();
        let noun = if count == 1 {
            "definition"
        } else {
            "definitions"
        };
        writeln!(
            writer,
            "  {} ({count} {noun})",
            output::terminal_text(folder.folder.path.as_str())
                .if_supports_color(Stream::Stdout, |text| text.bold()),
        )?;
        for definition in &folder.definitions {
            cancellation.bail_if_cancelled()?;
            writeln!(
                writer,
                "    {}  {}",
                definition
                    .id
                    .if_supports_color(Stream::Stdout, |id| id.green()),
                output::terminal_text(definition.name.as_str())
                    .if_supports_color(Stream::Stdout, |text| text.bold()),
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
    use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionUri;
    use cloud_terrastodon_command::CancellationToken;

    fn folder(path: &str) -> Arc<AzureDevOpsBuildFolder> {
        Arc::new(AzureDevOpsBuildFolder {
            path: path.parse().unwrap(),
            description: None,
            project: None,
            created_by: None,
            created_on: None,
            last_changed_by: None,
            last_changed_date: None,
        })
    }

    fn definition(id: i32, path: &str) -> Arc<AzureDevOpsBuildDefinitionReference> {
        let id = AzureDevOpsBuildDefinitionId::new(id).unwrap();
        Arc::new(AzureDevOpsBuildDefinitionReference {
            id,
            name: format!("Synthetic pipeline {id}").parse().unwrap(),
            path: path.parse().unwrap(),
            uri: AzureDevOpsBuildDefinitionUri::new(id),
            created_date: jiff::Timestamp::UNIX_EPOCH,
            revision: None,
            quality: None,
            authored_by: None,
            drafts: None,
            draft_of: None,
            queue: None,
            queue_status: None,
            r#type: None,
            url: None,
            project: None,
            links: None,
            latest_build: None,
            latest_completed_build: None,
            metrics: None,
        })
    }

    #[test]
    fn folder_listing_preserves_empty_folders_and_counts_direct_definitions() -> Result<()> {
        CancellationToken::new().with_scope(|cancellation| {
            let folders = group_folders(
                vec![
                    folder(r"\Team\CI"),
                    folder(r"\Empty"),
                    folder(r"\"),
                    folder(r"\Team"),
                ],
                vec![
                    definition(1, r"\Team"),
                    definition(2, r"\team"),
                    definition(3, r"\TEAM\CI"),
                    definition(4, r"\"),
                    definition(5, r"\TeamOther"),
                ],
            );
            assert_eq!(
                folders
                    .iter()
                    .map(|entry| entry.folder.path.as_str())
                    .collect::<Vec<_>>(),
                [r"\Team\CI", r"\Empty", r"\", r"\Team"]
            );
            assert_eq!(
                folders
                    .iter()
                    .map(|entry| entry
                        .definitions
                        .iter()
                        .map(|definition| definition.id.get())
                        .collect::<Vec<_>>())
                    .collect::<Vec<_>>(),
                [vec![3], vec![], vec![4], vec![1, 2]]
            );
            let mut rendered = Vec::new();
            write_folders(&folders, &mut rendered, &cancellation)?;
            let rendered = String::from_utf8(rendered)?;
            assert!(rendered.contains("(0 definitions)"));
            assert!(rendered.contains("(1 definition)"));
            assert!(rendered.contains("(2 definitions)"));
            assert!(rendered.contains("Synthetic pipeline 3"));
            assert!(!rendered.contains("Synthetic pipeline 5"));
            Ok(())
        })
    }
}
