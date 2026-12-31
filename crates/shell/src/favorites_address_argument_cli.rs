use crate::NavigationAddress;
use crate::navigation_account_required::NavigationAccountRequired;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::bail;
use facet::Facet;
use std::str::FromStr;

/// Figue's scalar syntax for a single verified address. Keep its canonical
/// copy text consistent with the typed destination on every conversion.
#[derive(Clone, Debug, Facet)]
#[facet(proxy=String)]
pub struct FavoritesAddressArgument {
    text: String,
}

impl FavoritesAddressArgument {
    pub fn resolve(self, executor: &CloudTerrastodonExecutor) -> eyre::Result<NavigationAddress> {
        NavigationAddress::parse_with(&self.text, |alias, namespace, source| {
            let alias = alias.to_string();
            match namespace {
                CloudTerrastodonAccountNamespace::Entra { tenant_id } => Ok(executor
                    .resolve_azure_authentication(tenant_id, Some(&alias), source)?
                    .account_id),
                CloudTerrastodonAccountNamespace::AzureDevOps { organization } => {
                    let AzureDevOpsAuthSelection::PersonalAccessToken { account_id } = executor
                        .resolve_azure_devops_authentication(
                            &organization,
                            None,
                            Some(&alias),
                            source,
                        )?
                    else {
                        bail!("Choose a PAT account for this organization");
                    };
                    Ok(account_id)
                }
                _ => {
                    bail!("Unsupported account namespace");
                }
            }
        })
    }
}

impl FromStr for FavoritesAddressArgument {
    type Err = eyre::Report;
    fn from_str(text: &str) -> eyre::Result<Self> {
        let text = match text.parse::<NavigationAddress>() {
            Ok(address) => address.text()?,
            Err(error) if error.is::<NavigationAccountRequired>() => text.trim().to_owned(),
            Err(error) => return Err(error),
        };
        Ok(Self { text })
    }
}
impl TryFrom<String> for FavoritesAddressArgument {
    type Error = eyre::Report;
    fn try_from(value: String) -> eyre::Result<Self> {
        value.parse()
    }
}
impl From<&FavoritesAddressArgument> for String {
    fn from(value: &FavoritesAddressArgument) -> Self {
        value.text.clone()
    }
}
