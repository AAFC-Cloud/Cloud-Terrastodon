use crate::Build;
use crate::Catalogue;
use crate::InventoryRow;
use crate::Origin;
use crate::command_claim::CommandClaim;
use cloud_terrastodon_ctmp::ModDescriptor;
use cloud_terrastodon_ctmp::Thing;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub catalogue: Catalogue,
    pub rows: Vec<InventoryRow>,
}

impl Snapshot {
    /// Only consult inactive advertisements after active route resolution.
    pub fn diagnose(&self, root: &str) -> Result<()> {
        let claims = |descriptor: &ModDescriptor| {
            descriptor
                .commands
                .iter()
                .any(|command| command.spellings().any(|name| name == root))
        };
        if self.active().any(|(_, descriptor)| claims(descriptor)) {
            return Ok(());
        }
        for row in self.rows.iter().filter(|r| !r.active) {
            if claims(self.catalogue.resolve(&row.key)?.1) {
                let reason = row.issue.as_deref().unwrap_or("disabled");
                eyre::bail!(
                    "Found `{root}`, but the {} mod is {reason}. Open Mods to review its version.",
                    row.id
                );
            }
        }
        Ok(())
    }

    /// Pair previously selected built-ins with the running host's versions.
    /// The host digest identifies a rebuild even when its version is unchanged.
    pub fn builtin_updates(&self) -> impl Iterator<Item = (&str, &InventoryRow)> {
        self.rows.iter().filter_map(|row| {
            if !row.present || row.selected {
                return None;
            }
            let previous = self.catalogue.selections.get(&row.id)?;
            let (old, _) = self.catalogue.resolve(previous).ok()?;
            let (current, _) = self.catalogue.resolve(&row.key).ok()?;
            (matches!(old.origin, Origin::BuiltIn) && matches!(current.origin, Origin::BuiltIn))
                .then_some((previous.as_str(), row))
        })
    }

    pub fn has_builtin(&self, id: &str) -> bool {
        self.active().any(|(build, descriptor)| {
            descriptor.id == id && matches!(build.origin, Origin::BuiltIn)
        })
    }

    pub fn require_builtin(&self, id: &str, command: &str) -> Result<()> {
        ensure!(
            self.has_builtin(id),
            "Found `{command}`, but the {id} mod is disabled. Open Mods to permit and activate it."
        );
        Ok(())
    }

    pub fn foreign(&self) -> impl Iterator<Item = (&Build, &ModDescriptor)> {
        self.active()
            .filter(|(build, _)| !matches!(build.origin, Origin::BuiltIn))
    }

    pub fn active(&self) -> impl Iterator<Item = (&Build, &ModDescriptor)> {
        self.rows
            .iter()
            .filter(|r| r.active)
            .filter_map(|r| self.catalogue.resolve(&r.key).ok())
    }

    pub fn row(&self, key: &str) -> Result<&InventoryRow> {
        self.rows
            .iter()
            .find(|r| r.key == key)
            .ok_or_else(|| eyre!("unknown version {key}"))
    }

    pub fn require_active(&self, key: &str) -> Result<()> {
        let row = self.row(key)?;
        ensure!(
            row.active,
            "{} is inactive: {}",
            row.id,
            row.issue.as_deref().unwrap_or("not permitted or selected")
        );
        Ok(())
    }

    pub(crate) fn observe(
        catalogue: Catalogue,
        builtin_commands: &dyn Fn(&str, &str) -> Vec<String>,
        mut verify: impl FnMut(&Build) -> Result<()>,
    ) -> Result<Self> {
        let mut rows = Vec::new();
        for build in catalogue.builds.values() {
            let issue = verify(build).err().map(|e| format!("{e:#}"));
            let origin = match &build.origin {
                Origin::BuiltIn => "built-in".to_owned(),
                Origin::InPlace(path) => format!("in place {}", path.display()),
                Origin::Managed { source, executable } => {
                    format!("managed {} from {}", executable.display(), source.display())
                }
            };
            for descriptor in &build.manifest.mods {
                let key = build.key(&descriptor.id);
                let Some(&added_on) = catalogue.added_on.get(&key) else {
                    continue;
                };
                rows.push(InventoryRow {
                    id: descriptor.id.clone(),
                    provider: build.manifest.provider.clone(),
                    version: build.manifest.version.clone(),
                    added_on,
                    origin: origin.clone(),
                    present: issue.is_none(),
                    issue: issue.clone(),
                    permitted: catalogue.permits.contains(&key),
                    selected: catalogue.selections.get(&descriptor.id) == Some(&key),
                    active: false,
                    key,
                });
            }
        }
        // Later successful selections keep their names if an older suspended
        // build reappears. A proposed change must preserve all active owners.
        let mut names: BTreeMap<&str, CommandClaim<'_>> = BTreeMap::new();
        let mut types: BTreeMap<&str, (&Thing, &str)> = BTreeMap::new();
        for owner in catalogue.order.iter().rev() {
            let Some(row) = rows
                .iter_mut()
                .find(|r| r.selected && r.permitted && r.present && &r.id == owner)
            else {
                continue;
            };
            let (build, descriptor) = catalogue.resolve(&row.key)?;
            let roots = descriptor
                .commands
                .iter()
                .flat_map(|command| {
                    command.spellings().map(move |name| {
                        (
                            name,
                            CommandClaim {
                                build,
                                owner,
                                command,
                            },
                        )
                    })
                })
                .collect::<BTreeMap<_, _>>();
            if let Some((name, previous, current)) = roots
                .iter()
                .find_map(|(&name, claim)| names.get(name).map(|other| (name, other, claim)))
            {
                row.issue = Some(format!(
                    "command {name:?} claimed by {} and {owner}\n{}\n{}",
                    previous.owner,
                    previous.describe(name, builtin_commands),
                    current.describe(name, builtin_commands),
                ));
                continue;
            }
            if let Some((id, previous)) = descriptor.things.iter().find_map(|(id, shape)| {
                let (old, previous) = types.get(id.as_str())?;
                (*old != shape).then_some((id, previous))
            }) {
                row.issue = Some(format!(
                    "incompatible Thing {id} from {previous} and {owner}"
                ));
                continue;
            }
            names.extend(roots);
            for (name, thing) in &descriptor.things {
                types.insert(name, (thing, owner));
            }
            row.active = true;
        }
        rows.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(Self { catalogue, rows })
    }
}
