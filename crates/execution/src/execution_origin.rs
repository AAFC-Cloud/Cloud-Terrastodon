/// Who initiated a command and whose selection rules apply to it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecutionOrigin {
    User,
    Agent,
}
