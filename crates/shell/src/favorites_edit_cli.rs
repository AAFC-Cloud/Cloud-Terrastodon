use crate::FavoriteFolderId;
use crate::FavoriteFormat;
use crate::FavoriteId;
use crate::FavoritesAddressArgument;
use crate::FavoritesLibrary;
use crate::FavoritesReport;
use crate::FavoritesStore;
use crate::favorites_resolution::convert;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

/// Change the label, folder or address of a saved location.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesEditArgs {
    /// Favorite ID.
    #[facet(figue::positional)]
    pub id: FavoriteId,
    /// New label.
    #[facet(figue::named, default)]
    pub name: Option<String>,
    /// Destination folder.
    #[facet(figue::named, default)]
    pub folder: Option<FavoriteFolderId>,
    /// Replacement address.
    #[facet(figue::named, default)]
    pub address: Option<FavoritesAddressArgument>,
    /// Convert to cli or portal-url.
    #[facet(figue::named, default)]
    pub format: Option<FavoriteFormat>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Confirm the reviewed change in account policy.
    #[facet(figue::named, default)]
    pub confirm: bool,
    /// Require the current library revision. Required with --confirm.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
}

impl FavoritesEditArgs {
    pub(crate) async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let old = library
            .favorite(self.id)
            .ok_or_else(|| eyre!("Favorite not found"))?;
        let source = self
            .address
            .map(|address| address.resolve(executor))
            .transpose()?
            .unwrap_or_else(|| old.address.clone());
        let address = convert(executor, source, self.format, self.authentication).await?;
        let changed = address.authentication() != old.address.authentication()
            || FavoriteFormat::of(&address) != FavoriteFormat::of(&old.address);
        let folder = self
            .folder
            .or_else(|| library.parent(self.id.into()))
            .ok_or_else(|| eyre!("Parent unavailable"))?;
        let draft = library.edit(
            self.id,
            folder,
            self.name.as_deref().unwrap_or(&old.name),
            address,
        )?;
        Ok(FavoritesReport::finish(
            store,
            executor,
            draft,
            self.revision,
            changed.then_some(self.confirm),
            "Edit favorite".into(),
            vec![self.id.into()],
        )?
        .output())
    }
}
