/// Whether a shell cell needs review before running and why.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum PortalShellCellTrust {
    #[default]
    Trusted,
    UntrustedClipboard,
    UntrustedImported,
}

impl PortalShellCellTrust {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Trusted => "Trusted",
            Self::UntrustedClipboard => "Untrusted · Clipboard",
            Self::UntrustedImported => "Untrusted · Imported",
        }
    }

    pub(super) fn tooltip(self) -> &'static str {
        match self {
            Self::Trusted => {
                "This cell can run without a separate source review. Pasting code requires review again."
            }
            Self::UntrustedClipboard => "This cell contains code pasted from the clipboard.",
            Self::UntrustedImported => "This cell came from an imported notebook.",
        }
    }
}
