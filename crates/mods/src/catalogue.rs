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
    /// The keys are the registered mod versions. A manifest alone only advertises
    /// capabilities. Legacy files without this index have no dated registrations.
    #[facet(default)]
    pub(crate) added_on: BTreeMap<String, jiff::Timestamp>,
    pub(crate) permits: BTreeSet<String>,
    pub(crate) selections: BTreeMap<String, String>,
    pub(crate) order: Vec<String>,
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
            .find(|m| m.id == owner && self.added_on.contains_key(key))
            .ok_or_else(|| eyre!("unknown mod version {key}"))?;
        Ok((build, descriptor))
    }

    /// Drop legacy approvals before re-registering the current host, even if
    /// its digest has not changed. One provider can still have dated siblings.
    pub(crate) fn prune_unregistered(&mut self) {
        self.builds.retain(|_, build| {
            build
                .manifest
                .mods
                .iter()
                .any(|m| self.added_on.contains_key(&build.key(&m.id)))
        });
        self.permits.retain(|key| self.added_on.contains_key(key));
        self.selections.retain(|_, key| self.permits.contains(key));
        self.order
            .retain(|owner| self.selections.contains_key(owner));
    }

    pub(crate) fn remember(&mut self, build: Build) {
        let added = jiff::Timestamp::now();
        for descriptor in &build.manifest.mods {
            self.added_on
                .entry(build.key(&descriptor.id))
                .or_insert(added);
        }
        self.builds.insert(build.digest.clone(), build);
    }

    pub(crate) fn apply(&mut self, changes: &[Change], host_digest: &str) -> Result<()> {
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
                        && build.digest == host_digest
                    {
                        bail!("deactivate current built-in mods instead of removing them");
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
                        self.added_on.remove(key);
                    }
                }
            }
        }
        for key in self.selections.values() {
            ensure!(self.permits.contains(key), "unpermitted version {key}");
        }
        self.prune_unregistered();
        Ok(())
    }
}
