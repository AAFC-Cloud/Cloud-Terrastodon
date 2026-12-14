use facet::Facet;
/// Inspect mod catalogue changes in a shell session.
#[derive(Clone, Facet)]
pub struct ModWatchArgs {
    #[facet(figue::subcommand)]
    pub command: ModWatchCommand,
}
#[derive(Clone, Facet)]
#[repr(u8)]
pub enum ModWatchCommand {
    /// Subscribe to changes in the mod catalogue.
    Event(super::ModEventArgs),
}
impl ModWatchArgs {
    pub(crate) fn events(&self) -> &super::ModEventArgs {
        let ModWatchCommand::Event(events) = &self.command;
        events
    }
    pub(crate) fn into_events(self) -> super::ModEventArgs {
        let ModWatchCommand::Event(events) = self.command;
        events
    }
}
