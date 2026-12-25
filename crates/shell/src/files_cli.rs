use crate::FilesListArgs;
use facet::Facet;

/// Inspect local directories with explicit scoped file capabilities.
#[derive(Debug, Clone, Facet)]
pub struct FilesArgs {
    #[facet(figue::subcommand)]
    pub command: FilesCommand,
}

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum FilesCommand {
    /// List files and subdirectories inside an absolute directory path.
    List(FilesListArgs),
}

cloud_terrastodon_registry::register_thing!(FilesArgs);
