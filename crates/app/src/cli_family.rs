use crate::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use std::future::Future;
use std::pin::Pin;

/// A terminal command group runs on the host's thread and can borrow local state.
pub type CliFamilyFuture<'a> = Pin<Box<dyn Future<Output = Result<CliOutput>> + 'a>>;

/// Dispatch a parsed command group through its own typed command tree.
pub trait CliFamily {
    fn invoke_family<'a>(&'a self, executor: &'a CloudTerrastodonExecutor) -> CliFamilyFuture<'a>;
}
