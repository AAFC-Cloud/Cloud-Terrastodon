use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet)]
#[repr(u8)]
pub enum SemanticRole {
    Pane,
    Button,
    Table,
    Text,
    List,
    ActionCell,
}
cloud_terrastodon_registry::register_thing!(SemanticRole);
