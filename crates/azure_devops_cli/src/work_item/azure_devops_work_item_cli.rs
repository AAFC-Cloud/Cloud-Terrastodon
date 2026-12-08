use crate::work_item::ancestors::AzureDevOpsWorkItemAncestorsArgs;
use crate::work_item::backlog::AzureDevOpsWorkItemBacklogArgs;
use crate::work_item::copy::AzureDevOpsWorkItemCopyArgs;
use crate::work_item::create::AzureDevOpsWorkItemCreateArgs;
use crate::work_item::field::AzureDevOpsWorkItemFieldArgs;
use crate::work_item::list::AzureDevOpsWorkItemListArgs;
use crate::work_item::query::AzureDevOpsWorkItemQueryArgs;
use crate::work_item::recent::AzureDevOpsWorkItemRecentArgs;
use crate::work_item::relation::AzureDevOpsWorkItemRelationArgs;
use crate::work_item::show::AzureDevOpsWorkItemShowArgs;
use crate::work_item::r#type::AzureDevOpsWorkItemTypeArgs;
use crate::work_item::update::AzureDevOpsWorkItemUpdateArgs;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Work items, saved queries, fields, and relations.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemArgs {
    #[facet(figue::subcommand)]
    pub command: AzureDevOpsWorkItemCommand,
}

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum AzureDevOpsWorkItemCommand {
    /// Fetch an explicit set of work item IDs.
    List(AzureDevOpsWorkItemListArgs),
    /// List the most recently changed work items in a project.
    Recent(AzureDevOpsWorkItemRecentArgs),
    /// Browse backlog levels and their work items by team.
    Backlog(AzureDevOpsWorkItemBacklogArgs),
    /// Read work items along one or more parent chains.
    Ancestors(AzureDevOpsWorkItemAncestorsArgs),
    /// Show one work item's fields and relations.
    Show(AzureDevOpsWorkItemShowArgs),
    /// Create a work item with typed fields and optional relations.
    Create(AzureDevOpsWorkItemCreateArgs),
    /// Apply a JSON Patch document to one work item.
    Update(AzureDevOpsWorkItemUpdateArgs),
    /// Copy writable fields and optionally all descendant work items.
    Copy(AzureDevOpsWorkItemCopyArgs),
    /// Read and write field values, or inspect field definitions.
    Field(AzureDevOpsWorkItemFieldArgs),
    /// Read and write links, or inspect relation types.
    Relation(AzureDevOpsWorkItemRelationArgs),
    /// Inspect project work item types and their field constraints.
    Type(AzureDevOpsWorkItemTypeArgs),
    /// List, inspect, execute, and create saved work item queries.
    Query(AzureDevOpsWorkItemQueryArgs),
}

impl AzureDevOpsWorkItemArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AzureDevOpsWorkItemCommand::List(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsWorkItemCommand::Recent(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsWorkItemCommand::Backlog(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsWorkItemCommand::Ancestors(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsWorkItemCommand::Show(args) => args.invoke(executor).await,
            AzureDevOpsWorkItemCommand::Create(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsWorkItemCommand::Update(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsWorkItemCommand::Copy(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsWorkItemCommand::Field(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsWorkItemCommand::Relation(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsWorkItemCommand::Type(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsWorkItemCommand::Query(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
