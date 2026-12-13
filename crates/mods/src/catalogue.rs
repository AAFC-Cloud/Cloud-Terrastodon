use crate::Build;
use crate::Change;
use crate::Origin;
use cloud_terrastodon_ctmp::ModDescriptor;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// Persisted facts. File presence and routability are derived observations.
#[derive(Debug, Default, Clone, PartialEq, Eq, Facet)]
pub struct Catalogue {
    pub(crate) builds: BTreeMap<String, Build>,
    pub(crate) permits: BTreeSet<String>,
    pub(crate) selections: BTreeMap<String, String>,
    pub(crate) order: Vec<String>,
    pub(crate) removed: BTreeSet<String>,
}

impl Catalogue {
    pub fn resolve(&self, key: &str) -> Result<(&Build, &ModDescriptor)> {
        let (owner, digest) = key
            .split_once('@')
            .ok_or_else(|| eyre!("expected mod-id@digest, got {key:?}"))?;
        let build = self
            .builds
            .get(digest)
            .ok_or_else(|| eyre!("unknown build {key}"))?;
        let descriptor = build
            .manifest
            .mods
            .iter()
            .find(|m| m.id == owner && !self.removed.contains(key))
            .ok_or_else(|| eyre!("unknown mod version {key}"))?;
        Ok((build, descriptor))
    }

    pub(crate) fn remember(&mut self, build: Build) {
        for descriptor in &build.manifest.mods {
            self.removed.remove(&build.key(&descriptor.id));
        }
        self.builds.insert(build.digest.clone(), build);
    }

    pub(crate) fn apply(&mut self, changes: &[Change]) -> Result<()> {
        let mut activating = BTreeSet::new();
        for change in changes {
            let key = match change {
                Change::Permit(key)
                | Change::Revoke(key)
                | Change::Activate(key)
                | Change::Deactivate(key)
                | Change::Remove(key) => key,
            };
            let (build, descriptor) = self.resolve(key)?;
            let owner = descriptor.id.clone();
            match change {
                Change::Permit(_) => {
                    self.permits.insert(key.clone());
                }
                Change::Activate(_) => {
                    ensure!(
                        activating.insert(owner.clone()),
                        "cannot activate two versions of {owner}"
                    );
                    self.order.retain(|item| item != &owner);
                    self.order.push(owner.clone());
                    self.selections.insert(owner, key.clone());
                }
                Change::Revoke(_) | Change::Deactivate(_) | Change::Remove(_) => {
                    if matches!(change, Change::Remove(_))
                        && matches!(build.origin, Origin::BuiltIn)
                    {
                        bail!("deactivate built-in mods instead of removing them");
                    }
                    if self.selections.get(&owner) == Some(key) {
                        self.selections.remove(&owner);
                        self.order.retain(|item| item != &owner);
                    } else if matches!(change, Change::Deactivate(_)) {
                        bail!("{key} is no longer selected");
                    }
                    if !matches!(change, Change::Deactivate(_)) {
                        self.permits.remove(key);
                    }
                    if matches!(change, Change::Remove(_)) {
                        self.removed.insert(key.clone());
                    }
                }
            }
        }
        for key in self.selections.values() {
            ensure!(self.permits.contains(key), "unpermitted version {key}");
        }
        Ok(())
    }
}
