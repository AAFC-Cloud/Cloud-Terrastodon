use crate::AgentAccountSignIn;
use cloud_terrastodon_auth_types::AzureBearerAuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountAlias;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// A resolved Azure account sign-in for a GUI notebook to hand off to the Accounts page.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct NotebookAccountSignIn {
    pub alias: CloudTerrastodonAccountAlias,
    // The credential source must support device-code sign-in when `device_code` is enabled.
    authentication: AzureBearerAuthenticationSelection,
    device_code: bool,
    pub reauthenticate: bool,
}

impl NotebookAccountSignIn {
    pub fn new(
        alias: CloudTerrastodonAccountAlias,
        authentication: AzureBearerAuthenticationSelection,
        device_code: bool,
        reauthenticate: bool,
    ) -> Result<Self> {
        ensure!(
            !device_code || authentication.auth_source == AzureBearerAuthSource::AzureCli,
            "--device-code requires the Azure CLI credential source"
        );
        Ok(Self {
            alias,
            authentication,
            device_code,
            reauthenticate,
        })
    }

    pub fn authentication(&self) -> AzureBearerAuthenticationSelection {
        self.authentication
    }

    pub fn uses_device_code(&self) -> bool {
        self.device_code
    }

    /// Convert to an interactive GUI sign-in when the selected source supports it.
    pub fn interactive_sign_in(&self) -> Option<AgentAccountSignIn> {
        AgentAccountSignIn::new(self.authentication, self.device_code, self.reauthenticate).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selection(auth_source: AzureBearerAuthSource) -> Result<AzureBearerAuthenticationSelection> {
        Ok(AzureBearerAuthenticationSelection {
            account_id: "22222222-2222-4222-8222-222222222222".parse()?,
            auth_source,
            tenant_id: "11111111-1111-4111-8111-111111111111".parse()?,
        })
    }

    #[test]
    fn enforces_device_code_source_and_interactive_handoff_support() -> Result<()> {
        let alias: CloudTerrastodonAccountAlias = "admin".parse()?;

        let cli = NotebookAccountSignIn::new(
            alias.clone(),
            selection(AzureBearerAuthSource::AzureCli)?,
            true,
            false,
        )?;
        let interactive = cli
            .interactive_sign_in()
            .expect("Azure CLI should support interactive GUI sign-in");
        assert!(interactive.uses_device_code());
        assert!(!interactive.reauthenticate);

        let browser = NotebookAccountSignIn::new(
            alias.clone(),
            selection(AzureBearerAuthSource::Browser)?,
            false,
            true,
        )?;
        let interactive = browser
            .interactive_sign_in()
            .expect("Browser should support interactive GUI sign-in");
        assert!(!interactive.uses_device_code());
        assert!(interactive.reauthenticate);

        let workload = NotebookAccountSignIn::new(
            alias.clone(),
            selection(AzureBearerAuthSource::WorkloadIdentity)?,
            false,
            false,
        )?;
        assert!(workload.interactive_sign_in().is_none());

        assert!(
            NotebookAccountSignIn::new(
                alias,
                selection(AzureBearerAuthSource::Browser)?,
                true,
                false,
            )
            .is_err()
        );
        Ok(())
    }
}
