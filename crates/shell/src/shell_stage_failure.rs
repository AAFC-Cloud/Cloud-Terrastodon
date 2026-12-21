use cloud_terrastodon_execution::ValueProvenance;
use eyre::Report;
use std::fmt;

/// Context on a failed stage. A command can fail before returning a CliOutput,
/// so the report itself must retain the restrictions of the input it consumed.
#[derive(Debug)]
pub(crate) struct ShellStageFailure {
    pub position: usize,
    pub command: String,
    pub provenance: ValueProvenance,
}

impl ShellStageFailure {
    pub fn wrap(error: Report, position: usize, command: &str, input: &ValueProvenance) -> Report {
        let provenance = match error.downcast_ref::<Self>() {
            Some(inner) => input.join(&inner.provenance),
            None => input.clone(),
        };
        error.wrap_err(Self {
            position,
            command: command.to_owned(),
            provenance,
        })
    }
}

impl fmt::Display for ShellStageFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Executing shell stage {} (`{}`)",
            self.position, self.command
        )
    }
}
