use crate::LiveFileHandle;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ResourceCapabilityRight as Right;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use std::sync::atomic::Ordering;
#[derive(Default, Facet)]
pub struct ReadCommand {
    #[facet(figue::named, default)]
    pub line: Option<usize>,
    #[facet(figue::named, default)]
    pub count: Option<usize>,
    #[facet(figue::named, default)]
    pub char_start: Option<usize>,
    #[facet(figue::named, default)]
    pub char_length: Option<usize>,
    #[facet(figue::named, default)]
    pub byte_offset: Option<u64>,
    #[facet(figue::named, default)]
    pub byte_length: Option<u64>,
    #[facet(figue::named, default)]
    pub as_utf8: bool,
    #[facet(figue::named, default)]
    pub raw: bool,
    #[facet(figue::named, default)]
    pub no_index_cache: bool,
}
impl ReadCommand {
    pub(crate) fn bytes(&self) -> bool {
        self.byte_offset.is_some() && !self.as_utf8
    }
    pub(crate) fn validate(&self) -> Result<()> {
        let modes = [
            self.line.is_some() || self.count.is_some(),
            self.char_start.is_some() || self.char_length.is_some(),
            self.byte_offset.is_some() || self.byte_length.is_some() || self.raw || self.as_utf8,
        ];
        ensure!(
            modes.into_iter().filter(|m| *m).count() <= 1,
            "Choose one read range"
        );
        ensure!(self.line != Some(0), "Line numbers start at one");
        ensure!(
            !modes[1] || self.char_start.is_some(),
            "Specify --char-start"
        );
        ensure!(
            !modes[2]
                || (self.byte_offset.is_some()
                    && self.byte_length.is_some()
                    && !(self.raw && self.as_utf8)),
            "Use --byte-offset and --byte-length with either --raw or --as-utf8"
        );
        Ok(())
    }
    pub(crate) fn invoke(
        &self,
        input: Option<CliOutput>,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        self.validate()?;
        LiveFileHandle::access(input, executor, Right::Read, |file, inner, _| {
            let scope = executor.cancellation();
            let mut index = inner
                .index
                .lock()
                .map_err(|_| eyre!("Index lock poisoned"))?;
            index.refresh(
                file,
                inner.write_revision.load(Ordering::Relaxed),
                self.no_index_cache,
            )?;
            if let (Some(offset), Some(length)) = (self.byte_offset, self.byte_length) {
                file.seek(SeekFrom::Start(offset))?;
                let mut data = Vec::new();
                let mut reader = file.take(length);
                let mut chunk = [0; 8192];
                loop {
                    scope.bail_if_cancelled()?;
                    let n = reader.read(&mut chunk)?;
                    if n == 0 {
                        break;
                    }
                    data.extend_from_slice(&chunk[..n]);
                }
                return Ok(if self.as_utf8 {
                    CliOutput::facet(String::from_utf8(data)?)
                } else {
                    CliOutput::facet(data)
                });
            }
            let text = if let Some(start) = self.char_start {
                index.slice(file, start, self.char_length, false, scope)?
            } else {
                index.slice(
                    file,
                    self.line.unwrap_or(1) - 1,
                    Some(self.count.unwrap_or(200)),
                    true,
                    scope,
                )?
            };
            Ok(CliOutput::facet(text))
        })
    }
}
cloud_terrastodon_registry::register_thing!(ReadCommand);
cloud_terrastodon_registry::register_agent_command!(ReadCommand,ask_by_default:false,effects=[Read]);
