use super::egui_demo_mode_clear_cli::EguiDemoModeClearArgs;
use super::egui_demo_mode_set_cli::EguiDemoModeSetArgs;
use cloud_terrastodon_command::CancellationScope;
use eyre::Result;
use facet::Facet;

/// Configure account isolation for the next GUI launch.
#[derive(Debug, Clone, Facet)]
pub struct EguiDemoModeArgs {
    #[facet(figue::subcommand)]
    pub command: EguiDemoModeCommand,
}

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum EguiDemoModeCommand {
    Set(EguiDemoModeSetArgs),
    Clear(EguiDemoModeClearArgs),
}

impl EguiDemoModeArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<()> {
        match self.command {
            EguiDemoModeCommand::Set(args) => Box::pin(args.invoke(cancellation)).await,
            EguiDemoModeCommand::Clear(args) => Box::pin(args.invoke(cancellation)).await,
        }
    }
}
