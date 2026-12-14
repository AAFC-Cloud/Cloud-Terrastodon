/// Context management uses the handler's classification, never the tool's reply text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OllamaToolOutcome {
    /// Preserve denials, unknown handlers and commands that may have had effects.
    #[default]
    Keep,
    /// The command could not be parsed or prepared and never ran.
    Invalid,
    Succeeded,
}
