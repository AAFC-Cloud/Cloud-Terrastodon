use cloud_terrastodon_mods::InventoryRow;
use facet::Facet;

/// One observed change to the local mod catalogue.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ModEventKind {
    /// A version became known to the catalogue.
    VersionDiscovered {
        key: String,
        id: String,
        version: String,
    },
    /// A version was forgotten from the catalogue.
    VersionRemoved { key: String },
    /// A version became permitted.
    PermitGranted { key: String },
    /// A version lost its permit.
    PermitRevoked { key: String },
    /// A version became the selected build for its mod.
    Activated { id: String, key: String },
    /// A version stopped being selected.
    Deactivated { id: String, key: String },
    /// A selected version became usable or unusable.
    ActiveChanged {
        id: String,
        key: String,
        active: bool,
        issue: Option<String>,
    },
}

impl ModEventKind {
    /// Compare two observations and describe only the fields that changed.
    pub fn changes(previous: &[InventoryRow], current: &[InventoryRow]) -> Vec<Self> {
        let mut changes = Vec::new();
        for row in current {
            let Some(old) = previous.iter().find(|old| old.key == row.key) else {
                changes.push(Self::VersionDiscovered {
                    key: row.key.clone(),
                    id: row.id.clone(),
                    version: row.version.clone(),
                });
                continue;
            };
            if !old.permitted && row.permitted {
                changes.push(Self::PermitGranted {
                    key: row.key.clone(),
                });
            } else if old.permitted && !row.permitted {
                changes.push(Self::PermitRevoked {
                    key: row.key.clone(),
                });
            }
            if !old.selected && row.selected {
                changes.push(Self::Activated {
                    id: row.id.clone(),
                    key: row.key.clone(),
                });
            } else if old.selected && !row.selected {
                changes.push(Self::Deactivated {
                    id: row.id.clone(),
                    key: row.key.clone(),
                });
            }
            if old.active != row.active {
                changes.push(Self::ActiveChanged {
                    id: row.id.clone(),
                    key: row.key.clone(),
                    active: row.active,
                    issue: row.issue.clone(),
                });
            }
        }
        for old in previous {
            if !current.iter().any(|row| row.key == old.key) {
                changes.push(Self::VersionRemoved {
                    key: old.key.clone(),
                });
            }
        }
        changes
    }
}

cloud_terrastodon_registry::register_thing!(ModEventKind);
