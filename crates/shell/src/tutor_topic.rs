use facet::Facet;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum TutorTopic {
    Shell,
    Pipes,
    CoreCommands,
    ContextRewriting,
    Files,
    Search,
    Capabilities,
    Azure,
    Notebooks,
}
cloud_terrastodon_registry::register_thing!(TutorTopic);
