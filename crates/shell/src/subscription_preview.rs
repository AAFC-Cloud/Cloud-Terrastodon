/// Result of checking a protected inventory without fetching data.
/// No variant is a token that can be exchanged for a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionPreview {
    /// The read or a required stage was denied or awaits authorization.
    Blocked,
    /// Reading is permitted, but there is no proof of a safe result.
    Withheld(&'static str),
    /// The row condition holds. Other disclosure rules still apply.
    Satisfied,
}
