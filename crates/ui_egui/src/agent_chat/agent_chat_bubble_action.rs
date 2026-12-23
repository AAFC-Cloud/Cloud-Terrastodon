use crate::portal_tab_open::PortalTabOpen;

/// Action triggered from an Agent Chat message bubble's declarative action surface or context menu.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum AgentChatBubbleAction {
    /// Immediately enqueue the message again and resume execution if idle/failed.
    Resend,
    /// Load the message text (and attachments when present) back into the composer for editing.
    EditAndResend,
    /// Navigate to a portal destination (for example `PortalPage::ChatTheme` or `PortalPage::Theme`).
    Navigate(PortalTabOpen),
}
