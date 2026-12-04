use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use tokio::sync::oneshot;

/// An approved sign-in handed to the window for private user interaction.
pub(super) struct AgentChatAccountSignIn {
    pub sign_in: AgentAccountSignIn,
    pub started: oneshot::Sender<Result<(), &'static str>>,
}
