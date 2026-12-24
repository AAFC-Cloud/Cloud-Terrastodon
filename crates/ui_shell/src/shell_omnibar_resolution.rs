/// Result returned by a shell host when the user submits text in the Omnibar.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ShellOmnibarResolution<R> {
    Navigate(R),
    OpenNewTab(R),
    Error(String),
    NoOp,
}
