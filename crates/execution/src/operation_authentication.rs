use cloud_terrastodon_auth_types::AuthenticationSelection;
use url::Url;

/// The identity and service target an operation asks the executor to admit.
pub struct OperationAuthentication {
    pub selection: AuthenticationSelection,
    pub target: Url,
}
