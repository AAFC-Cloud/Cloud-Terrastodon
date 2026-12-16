use crate::auth_preflight_cli::AuthPreflightArgs;
use facet::Facet;
#[derive(Facet)]
pub struct AuthCommand {
    #[facet(figue::subcommand)]
    pub command: AuthSubcommand,
}
#[derive(Facet)]
#[repr(u8)]
pub enum AuthSubcommand {
    /// Inspect a quoted shell expression without running it.
    Preflight(AuthPreflightArgs),
}
cloud_terrastodon_registry::register_thing!(AuthCommand);
