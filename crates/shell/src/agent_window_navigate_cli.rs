use facet::Facet;

/// Open a portal page, Shell destination, chat or notebook. Defaults to a new tab.
///
/// Use shell, chats or agent-chat to open Chats. Other Shell destinations
/// include notebooks, examples, models, profiles (or rules), system-prompt,
/// rules/history[/PROFILE], commands, registry, registry/things, registry/operations, registry/functions,
/// registry/type/NAME, mods, mods/add, chat/ID, chat/ID/context[/rich|/json] and notebook/ID.
/// Portal pages include home, resources, resource-groups, subscriptions and excalidraw.
/// Use excalidraw/folders or excalidraw/ID[/editor|/export|/history] for a managed drawing.
/// Quote "excalidraw/ID/find/SEARCH TEXT" to bring a match into view in the editor.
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
cloud_terrastodon_registry::register_agent_command!(AgentWindowNavigateArgs, effects = [Write]);
