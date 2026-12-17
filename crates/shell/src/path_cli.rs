use crate::PathJoinArgs;
use facet::Facet;
#[derive(Facet)]
pub struct PathArgs {
    #[facet(figue::subcommand)]
    pub command: PathCommand,
}
#[derive(Facet)]
#[repr(u8)]
pub enum PathCommand {
    /// Combine a base and relative segments without accessing disk.
    Join(PathJoinArgs),
}
impl PathArgs {
    pub(crate) fn join(&self) -> &PathJoinArgs {
        let PathCommand::Join(a) = &self.command;
        a
    }
}
