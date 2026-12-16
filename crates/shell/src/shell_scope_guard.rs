use crate::shell_variable_access::ShellVariableAccess;

/// Restore the caller's lexical depth even when the invocation future is dropped.
pub(crate) struct ShellScopeGuard<'a> {
    pub access: ShellVariableAccess<'a>,
    saved_depth: usize,
}
impl<'a> ShellScopeGuard<'a> {
    pub fn new(access: ShellVariableAccess<'a>) -> Self {
        let saved_depth = access.read().map_or(0, |v| v.depth());
        Self {
            access,
            saved_depth,
        }
    }
}
impl Drop for ShellScopeGuard<'_> {
    fn drop(&mut self) {
        if let Some(vars) = self.access.write() {
            vars.pop_to_depth(self.saved_depth);
        }
    }
}
