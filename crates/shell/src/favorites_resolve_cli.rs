use crate::FavoriteId;
use crate::FavoritesLibrary;
use crate::FavoritesStore;
use crate::NavigationAddress;
use crate::PortalLocation;
use crate::ShellEntraGroupSelection;
use crate::favorites_resolution::resolve;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure::EntraGroupLookup;
use cloud_terrastodon_azure::EntraGroupSelectionRequest;
use cloud_terrastodon_azure_devops_cli::work_item::show::AzureDevOpsWorkItemShowArgs;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemExpand;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;

/// Read a favorited work item or selected groups as a typed value.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesResolveArgs {
    /// Favorite ID.
    #[facet(figue::positional)]
    pub id: FavoriteId,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Refresh cached results before returning the value.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl FavoritesResolveArgs {
    pub(crate) async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        _store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let favorite = library
            .favorite(self.id)
            .ok_or_else(|| eyre!("Favorite not found"))?;
        ensure!(
            favorite.address.single_group().is_some()
                || matches!(
                    &favorite.address,
                    NavigationAddress::Selection { .. }
                        | NavigationAddress::WorkItem { .. }
                        | NavigationAddress::Portal(PortalLocation::WorkItem { .. })
                ),
            "This favorite is for navigation only"
        );
        let address = resolve(
            executor,
            &favorite.address,
            self.authentication,
            self.no_cache,
        )
        .await?;
        let (group_ids, authentication) = match address {
            NavigationAddress::WorkItem {
                organization,
                project,
                id,
                authentication,
            } => {
                ensure!(
                    executor.account_scope().is_none(),
                    "Work item capture is unavailable in demo mode"
                );
                let item = AzureDevOpsWorkItemShowArgs {
                    organization,
                    project: project.into(),
                    authentication: authentication.into(),
                    id,
                    expand: AzureDevOpsWorkItemExpand::All,
                    as_of: None,
                    fields: None,
                    no_cache: self.no_cache,
                }
                .execute(executor)
                .await?;
                ensure!(
                    item.id == id,
                    "The returned item does not match the saved work item"
                );
                return Ok(CliOutput::facet(item));
            }
            NavigationAddress::Selection {
                group_ids,
                authentication,
            } => (group_ids, authentication),
            other => {
                let (group_id, authentication) = other
                    .single_group()
                    .ok_or_else(|| eyre!("No capture adapter for this location"))?;
                (vec![group_id], authentication)
            }
        };
        let rows = EntraGroupSelectionRequest {
            group_ids,
            authentication,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;
        let groups = rows.into_iter().map(|row| match row {
            EntraGroupLookup::Found(group) => Ok(group),
            other => Err(eyre!("Group {} unavailable. Review the group selection before retrying with --no-cache.", other.id())),
        }).collect::<Result<Vec<_>>>()?;
        let selection = ShellEntraGroupSelection::new(authentication, groups);
        if executor.account_scope().is_some() {
            Ok(CliOutput::facet(selection.into_demo_selection()))
        } else {
            Ok(CliOutput::facet(selection))
        }
    }
}
