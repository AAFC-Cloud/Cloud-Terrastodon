use facet::Facet;
use std::collections::BTreeMap;

/// Keys are exported names. Edges point to qualified Thing identities,
/// so cyclic types need no artificial depth limit during reflection.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum Thing {
    Scalar(String),
    Tuple(Vec<String>),
    Tagged {
        tag: String,
        content: Option<String>,
        variants: BTreeMap<String, BTreeMap<String, String>>,
    },
    Untagged(BTreeMap<String, BTreeMap<String, String>>),
    Record(BTreeMap<String, String>),
    Enum(BTreeMap<String, BTreeMap<String, String>>),
    List(String),
    Optional(String),
    Pointer(String),
    Map {
        key: String,
        value: String,
    },
    Result {
        ok: String,
        error: String,
    },
    Opaque,
}

impl Thing {
    pub(crate) fn references(&self) -> Vec<&String> {
        match self {
            Self::Scalar(_) | Self::Opaque => Vec::new(),
            Self::List(item) | Self::Optional(item) | Self::Pointer(item) => vec![item],
            Self::Record(fields) => fields.values().collect(),
            Self::Tuple(items) => items.iter().collect(),
            Self::Tagged { variants, .. } | Self::Untagged(variants) | Self::Enum(variants) => {
                variants
                    .values()
                    .flat_map(|fields| fields.values())
                    .collect()
            }
            Self::Map { key, value } => vec![key, value],
            Self::Result { ok, error } => vec![ok, error],
        }
    }
}
