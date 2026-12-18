use crate::AgentShellStage;
use crate::ShellRunAs;
use crate::shell_row_command::ShellRowCommand;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_row_program::ShellRowProgram;
use facet::Shape;
use std::num::NonZeroUsize;

/// A segment of fixed shell commands or an operation with its own current row.
pub(crate) enum ShellRowPipelineStage {
    RunAs {
        identity: ShellRunAs,
        approval: Box<AgentShellStage>,
    },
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
