use facet::Facet;
/// Wait for an explicit response before continuing.
#[derive(Clone, Facet)]
pub struct PauseCommand {
    /// Label displayed while waiting.
    #[facet(figue::positional)]
    pub message: Option<String>,
}
cloud_terrastodon_registry::register_thing!(PauseCommand);
cloud_terrastodon_registry::register_agent_command!(PauseCommand, ask_by_default: true, effects = [Solicit]);
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use std::io::IsTerminal;
use std::io::Write;
use tokio::sync::oneshot;

tokio::task_local! {
    static PAUSE: Box<dyn Fn(String) -> oneshot::Receiver<()> + Send + Sync>;
}

pub async fn with_pause_handler<T>(
    handler: impl Fn(String) -> oneshot::Receiver<()> + Send + Sync + 'static,
    future: impl Future<Output = T>,
) -> T {
    PAUSE.scope(Box::new(handler), future).await
}

pub(crate) async fn pause(
    message: Option<String>,
    executor: &CloudTerrastodonExecutor,
    input: Option<CliOutput>,
) -> Result<CliOutput> {
    let message = message.unwrap_or_else(|| "Continue".to_owned());
    let rx = match PAUSE.try_with(|handler| handler(message.clone())) {
        Ok(rx) => rx,
        Err(_) => {
            ensure!(
                executor.origin() == ExecutionOrigin::User
                    && std::io::stdin().is_terminal()
                    && std::io::stderr().is_terminal(),
                "pause requires an interactive responder"
            );
            eprint!("{message} [Enter] ");
            std::io::stderr().flush()?;
            let (tx, rx) = oneshot::channel();
            std::thread::Builder::new()
                .name("ct-pause".to_owned())
                .spawn(
                    move || match std::io::stdin().read_line(&mut String::new()) {
                        Ok(0) => {}
                        Ok(_) => {
                            if tx.send(()).is_err() {
                                tracing::debug!("Pause already dismissed");
                            }
                        }
                        Err(error) => tracing::warn!(%error, "Reading pause response failed"),
                    },
                )?;
            rx
        }
    };
    tokio::select! {
        biased;
        _ = executor.cancellation().cancelled() => return Err(eyre!("pause cancelled")),
        response = rx => response.wrap_err("pause dismissed without a response")?,
    }
    Ok(input.unwrap_or_else(CliOutput::none))
}
