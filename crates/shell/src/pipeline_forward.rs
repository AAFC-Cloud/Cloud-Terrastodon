use crate::ShellRunAs;
use crate::ShellVariables;
use crate::shell_variable_access::ShellVariableAccess;
use crate::stream_pipeline::StreamPipeline;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;

/// A forwarding stage can restrict a value or give it a name. Only the
/// eventual consumer can materialize it. An empty pipe stays empty across
/// a caller transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PipelineForward<'a> {
    Identity,
    Hide,
    Store(&'a str),
    Restrict(ShellRunAs),
}

impl PipelineForward<'_> {
    pub(crate) fn validate(self, present: bool, following: bool) -> Result<()> {
        match self {
            Self::Restrict(_) => ensure!(following, "run-as requires a following pipeline stage"),
            Self::Store(name) => {
                ShellVariables::validate_name(name)?;
                ensure!(present, "var set requires a value or pipeline input");
            }
            Self::Hide => ensure!(present, "hide requires output from a previous command"),
            Self::Identity => ensure!(present, "forwarding requires pipeline input"),
        }
        Ok(())
    }

    pub(crate) fn provenance(self, input: ValueProvenance) -> ValueProvenance {
        match self {
            Self::Hide => input.mark_hidden(),
            Self::Identity | Self::Store(_) | Self::Restrict(_) => input,
        }
    }

    pub(crate) fn apply(
        self,
        input: Option<CliOutput>,
        lineage: ValueProvenance,
        variables: &mut ShellVariableAccess<'_>,
        mut pending: Option<&mut StreamPipeline>,
    ) -> Result<Option<CliOutput>> {
        if matches!(self, Self::Restrict(_)) {
            return Ok(input);
        }
        if let Some(queue) = &mut pending {
            queue.restrict(&lineage);
        }
        let output = input
            .ok_or_else(|| eyre!("Missing forwarded pipeline input"))?
            .with_provenance(lineage);
        if let Self::Store(name) = self {
            let workspace = variables
                .write()
                .ok_or_else(|| eyre!("var set requires a writable shell workspace"))?;
            match pending {
                // Storing the handle here would expose the unfiltered stream.
                Some(queue) => queue.store_result(name),
                None => workspace.set(name, output.clone_value())?,
            }
        }
        Ok(Some(output))
    }
}
