use cloud_terrastodon_app::CliOutput;
use facet_reflect::Peek;

/// Type-erased reflected snapshot of a parsed command's arguments for UI inspection.
#[derive(Debug)]
pub struct ShellCommandArgsSnapshot(CliOutput);

impl ShellCommandArgsSnapshot {
    #[must_use]
    pub fn new(output: CliOutput) -> Self {
        Self(output)
    }

    /// Borrow the underlying [`CliOutput`] so output viewers can render Tree, Facet Pretty, or JSON.
    #[must_use]
    pub fn output(&self) -> &CliOutput {
        &self.0
    }

    /// Inspect the reflected Facet argument struct directly.
    #[must_use]
    pub fn peek_facet(&self) -> Option<Peek<'_, 'static>> {
        self.0.peek_facet()
    }
}

impl Clone for ShellCommandArgsSnapshot {
    fn clone(&self) -> Self {
        Self(self.0.clone_value())
    }
}

impl PartialEq for ShellCommandArgsSnapshot {
    fn eq(&self, other: &Self) -> bool {
        self.peek_facet().map(|peek| peek.shape()) == other.peek_facet().map(|peek| peek.shape())
    }
}

impl Eq for ShellCommandArgsSnapshot {}
