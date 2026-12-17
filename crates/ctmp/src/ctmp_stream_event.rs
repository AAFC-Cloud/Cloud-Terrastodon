use crate::CtmpItemError;
use facet::Facet;
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum CtmpStreamEvent {
    Item(Result<String, CtmpItemError>),
    StateUpdate {
        type_name: String,
        payload_json: String,
    },
    Diagnostic(String),
    Progress {
        items: u64,
        bytes: u64,
    },
    Completed {
        #[facet(default)]
        summary_json: Option<String>,
    },
    Cancelled {
        #[facet(default)]
        summary_json: Option<String>,
    },
    Failed(String),
}
cloud_terrastodon_registry::register_thing!(CtmpStreamEvent);
