use facet::Facet;

/// Open resource-groups, subscriptions, resources, home, mods, notebooks, agent-chat, chat/ID or chat/ID/context[/rich|/json]. Defaults to a new tab.
#[derive(Debug, Facet)]
pub struct AgentWindowNavigateArgs {
    #[facet(figue::positional)]
    pub page: String,
    #[facet(figue::named, default)]
    pub current: bool,
    #[facet(figue::named)]
    pub pid: Option<u32>,
}
cloud_terrastodon_registry::register_thing!(AgentWindowNavigateArgs);
cloud_terrastodon_registry::register_agent_command!(AgentWindowNavigateArgs, ask_by_default: true, effects = [Write]);
