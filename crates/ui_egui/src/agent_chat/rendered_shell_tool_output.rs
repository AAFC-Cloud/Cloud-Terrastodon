use cloud_terrastodon_app::OutputFormat;

/// A shell tool result rendered for sharing, or the measured overflow when it
/// does not fit the current token allowance.
pub(super) enum RenderedShellToolOutput {
    Fitted {
        payload: String,
    },
    TooLarge {
        format: OutputFormat,
        actual_bytes: usize,
        actual_capped: bool,
    },
}
