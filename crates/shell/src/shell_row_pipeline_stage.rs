use crate::AgentShellStage;
use crate::shell_row_command::ShellRowCommand;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_row_program::ShellRowProgram;
use crate::shell_token::ShellToken;
use facet::Shape;
use std::num::NonZeroUsize;

/// A segment of fixed shell commands or an operation with its own current row.
pub(crate) enum ShellRowPipelineStage {
    Block(Vec<ShellToken>),
    Commands {
        arguments: Vec<ShellRowCommand>,
        output_shape: Option<&'static Shape>,
    },
    Row {
        approval: Box<AgentShellStage>,
        program: ShellRowProgram,
        operation: ShellRowOperation,
        parallelism: Option<NonZeroUsize>,
    },
}
