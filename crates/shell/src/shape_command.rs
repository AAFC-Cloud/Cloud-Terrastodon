use crate::shape_list_command::ShapeListCommand;
use crate::shape_show_command::ShapeShowCommand;
use facet::Facet;

/// Inspect Facet types. Omit the subcommand to use `shape show`.
#[derive(Facet)]
pub struct ShapeCommand {
    #[facet(figue::subcommand)]
    pub command: ShapeSubcommand,
}

#[derive(Facet)]
#[repr(u8)]
pub enum ShapeSubcommand {
    /// Describe a registered type or the preceding pipeline's result type.
    Show(ShapeShowCommand),
    /// List the Facet shapes available in the linked registry.
    List(ShapeListCommand),
}

impl ShapeCommand {
    pub(crate) const SHOW_ALIASES: [&str; 2] = ["shape", "describe"];

    pub(crate) fn defaults_to_show(name: &str, next: Option<&str>) -> bool {
        Self::SHOW_ALIASES.contains(&name)
            && next.is_none_or(|word| !matches!(word, "show" | "list" | "help" | "--help" | "-h"))
    }
}

cloud_terrastodon_registry::register_thing!(ShapeCommand);
