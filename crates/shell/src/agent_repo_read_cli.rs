use facet::Facet;

/// Read numbered Rust source lines under crates/ (defaults to 80, maximum 300).
#[derive(Debug, Facet)]
pub struct AgentRepoReadArgs {
    #[facet(figue::positional)]
    pub path: std::path::PathBuf,
    #[facet(figue::named)]
    pub line: Option<usize>,
    #[facet(figue::named)]
    pub count: Option<usize>,
}
cloud_terrastodon_registry::register_thing!(AgentRepoReadArgs);
cloud_terrastodon_registry::register_agent_command!(AgentRepoReadArgs, ask_by_default: false, effects = [Read]);
