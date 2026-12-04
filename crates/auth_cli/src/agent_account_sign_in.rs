use cloud_terrastodon_auth_types::AzureBearerAuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use eyre::Result;
use eyre::ensure;

/// A resolved Agent Chat sign-in for the window to hand off to the user.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct AgentAccountSignIn {
    // The authentication source must support the requested interactive method.
    authentication: AzureBearerAuthenticationSelection,
    device_code: bool,
    pub reauthenticate: bool,
}

impl AgentAccountSignIn {
    pub fn new(
        authentication: AzureBearerAuthenticationSelection,
        device_code: bool,
        reauthenticate: bool,
    ) -> Result<Self> {
        ensure!(
            matches!(
                authentication.auth_source,
                AzureBearerAuthSource::AzureCli | AzureBearerAuthSource::Browser
            ),
            "Agent Chat sign-in requires --source azure-cli or --source browser"
        );
        ensure!(
            !device_code || authentication.auth_source == AzureBearerAuthSource::AzureCli,
            "--device-code requires --source azure-cli"
        );
        Ok(Self {
            authentication,
            device_code,
            reauthenticate,
        })
    }

    pub fn authentication(self) -> AzureBearerAuthenticationSelection {
        self.authentication
    }

    pub fn uses_device_code(self) -> bool {
        self.device_code
    }
}
