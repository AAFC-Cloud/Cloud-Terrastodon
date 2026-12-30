use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_registry::RegisteredShape;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Def;
use facet::Facet;
use tokio::sync::oneshot;

/// Request one existing typed value from a human notebook user.
#[derive(Clone, Facet)]
pub struct SolicitCommand {
    #[facet(figue::positional)]
    pub name: String,
    #[facet(figue::positional)]
    pub as_keyword: String,
    #[facet(figue::positional)]
    pub target: RegisteredShape,
}

cloud_terrastodon_registry::register_thing!(SolicitCommand);
cloud_terrastodon_registry::register_agent_command!(SolicitCommand, effects = [Solicit]);

tokio::task_local! {
    static RESPONDER: Box<dyn Fn(SolicitCommand) -> oneshot::Receiver<CliOutput> + Send + Sync>;
}

pub async fn with_solicit_handler<T>(
    handler: impl Fn(SolicitCommand) -> oneshot::Receiver<CliOutput> + Send + Sync + 'static,
    future: impl Future<Output = T>,
) -> T {
    RESPONDER.scope(Box::new(handler), future).await
}

impl SolicitCommand {
    pub(crate) fn validate(&self) -> Result<()> {
        ShellVariables::validate_name(&self.name)?;
        ensure!(self.as_keyword == "as", "Use solicit NAME as TYPE");
        Ok(())
    }

    pub fn accepts(&self, value: &CliOutput) -> bool {
        let Some(peek) = value.peek_facet() else {
            return false;
        };
        let mut shape = peek.shape();
        // Portal snapshots may share an Arc. Do not unwrap collections or options.
        while !shape.is_shape(self.target.shape()) {
            let Def::Pointer(pointer) = shape.def else {
                return false;
            };
            let Some(inner) = pointer.pointee() else {
                return false;
            };
            if inner.is_shape(shape) {
                return false;
            }
            shape = inner;
        }
        true
    }

    pub(crate) async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        ensure!(
            executor.caller().is_human(),
            "Only a human can provide notebook inputs"
        );
        let response = RESPONDER
            .try_with(|handler| handler(self.clone()))
            .map_err(|_| eyre!("solicit requires an interactive notebook"))?;
        let value = tokio::select! {
            biased;
            _ = executor.cancellation().cancelled() => return Err(eyre!("Input cancelled")),
            result = response => result.wrap_err("Input dismissed")?,
        };
        ensure!(
            self.accepts(&value),
            "Expected {} for {}",
            self.target,
            self.name
        );
        Ok(value)
    }
}
