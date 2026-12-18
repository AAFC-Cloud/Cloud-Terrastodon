use crate::LiveFileHandle;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ResourceCapabilityRight as Right;
use eyre::Result;
use facet::Facet;
use std::io::Seek;
use std::io::Write;
use std::sync::atomic::Ordering;
#[derive(Facet)]
pub struct WriteCommand {
    #[facet(figue::named)]
    pub text: String,
    #[facet(figue::named, default)]
    pub truncate: bool,
}
impl WriteCommand {
    pub(crate) fn right(truncate: bool, available: &[Right]) -> Right {
        if !truncate && available.contains(&Right::Append) {
            Right::Append
        } else {
            Right::Write
        }
    }
    pub(crate) fn invoke(
        &self,
        input: Option<CliOutput>,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let right = input
            .as_ref()
            .and_then(CliOutput::live_handle)
            .map(|h| Self::right(self.truncate, &h.descriptor().rights))
            .unwrap_or(Right::Write);
        LiveFileHandle::access(input, executor, right, |file, inner, append| {
            // A short or failed write may already have changed the file.
            inner.write_revision.fetch_add(1, Ordering::Relaxed);
            if !append {
                file.rewind()?;
            }
            if self.truncate {
                file.set_len(0)?;
            }
            file.write_all(self.text.as_bytes())?;
            file.flush()?;
            Ok(CliOutput::facet(self.text.len()))
        })
    }
}
cloud_terrastodon_registry::register_thing!(WriteCommand);
cloud_terrastodon_registry::register_agent_command!(WriteCommand,ask_by_default:false,effects=[Write]);
