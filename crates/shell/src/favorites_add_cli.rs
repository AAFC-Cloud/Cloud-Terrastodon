use crate::FavoriteFolderId;
use crate::FavoriteFormat;
use crate::FavoritesAddressArgument;
use crate::FavoritesLibrary;
use crate::FavoritesReport;
use crate::FavoritesStore;
use crate::favorites_resolution::convert;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Save a validated native location.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesAddArgs {
    /// Name to display.
    #[facet(figue::named)]
    pub name: String,
    /// Parent folder ID, bar or other.
    #[facet(figue::named)]
    pub folder: FavoriteFolderId,
    /// One complete Cloud Terrastodon location or HTTPS portal link.
    #[facet(figue::named)]
    pub address: FavoritesAddressArgument,
    /// Convert explicitly to cli or portal-url.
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

impl FavoritesAddArgs {
    pub(crate) async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let source = self.address.resolve(executor)?;
        let policy = FavoriteFormat::of(&source);
        let address = convert(executor, source, self.format, self.authentication).await?;
        let confirm = (policy != FavoriteFormat::of(&address)).then_some(self.confirm);
        let (draft, id) = library.add(self.folder, &self.name, address)?;
        Ok(FavoritesReport::finish(
            store,
            executor,
            draft,
            self.revision,
            confirm,
            "Add favorite".into(),
            vec![id.into()],
        )?
        .output())
    }
}
