use crate::LiveHandleId;
use crate::ResourceKind;
use facet::Facet;

/// Origin metadata retained without copying the originating value.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ProvenanceSource {
    CliArg {
        arg: String,
    },
    EnvVar {
        var: String,
    },
    ConfigFile {
        path: String,
        key_path: String,
    },
    Default,
    OperationOutput {
        operation: String,
        #[facet(default)]
        tool_call_id: Option<String>,
    },
    Projection {
        path: String,
    },
    ShellVariable {
        name: String,
    },
    Literal,
    LiveHandle {
        handle_id: LiveHandleId,
        kind: ResourceKind,
    },
    Declassified {
        authority: String,
    },
}

cloud_terrastodon_registry::register_thing!(ProvenanceSource);
