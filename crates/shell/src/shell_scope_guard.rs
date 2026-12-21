use crate::CommandProfileId;
use crate::shell_variable_access::ShellVariableAccess;

/// Restore the caller's lexical depth even when the invocation future is dropped.
pub(crate) struct ShellScopeGuard<'a> {
    pub access: ShellVariableAccess<'a>,
    saved_depth: usize,
    previous_profile: Option<CommandProfileId>,
}
impl<'a> ShellScopeGuard<'a> {
    pub fn new(access: ShellVariableAccess<'a>) -> Self {
        let saved_depth = access.read().map_or(0, |v| v.depth());
        Self {
            access,
            saved_depth,
            previous_profile: None,
        }
    }

    /// Drop also runs when cancellation interrupts a nested notebook invocation.
    pub fn with_profile(mut self, profile: CommandProfileId) -> Self {
        if let Some(vars) = self.access.write() {
            self.previous_profile = Some(std::mem::replace(&mut vars.rule_profile, profile));
        }
        self
    }
}
impl Drop for ShellScopeGuard<'_> {
    fn drop(&mut self) {
        if let Some(vars) = self.access.write() {
            vars.pop_to_depth(self.saved_depth);
            if let Some(previous) = self.previous_profile.take() {
                vars.rule_profile = previous;
            }
        }
    }
}
