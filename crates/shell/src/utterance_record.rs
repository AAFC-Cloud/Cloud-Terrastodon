use facet::Facet;
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]

pub struct UtteranceRecord {
    pub sequence_index: u64,
    pub time: UtteranceTime,
    pub text: String,
    #[facet(default)]
    pub document_path: Option<String>,
}
use super::UtteranceTime;
cloud_terrastodon_registry::register_thing!(UtteranceRecord);
