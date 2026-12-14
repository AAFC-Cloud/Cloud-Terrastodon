use crate::shell_stream::ShellStream;
use std::sync::Arc;
pub(crate) struct ShellStreamHandle(pub Arc<ShellStream>);
