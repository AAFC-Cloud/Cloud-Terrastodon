use crate::Command;
use crate::ModDescriptor;
use crate::Output;
use crate::PROTOCOL;
use crate::Thing;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(deny_unknown_fields)]
pub struct Manifest {
    pub protocol: u32,
    pub provider: String,
    pub version: String,
    pub mods: Vec<ModDescriptor>,
    /// Relative file names with SHA-256 digests. The final executable's
    /// digest is computed by the host after packaging and signing.
    pub dependencies: BTreeMap<String, String>,
}

impl Manifest {
    /// Export from the trusted linked build before application startup. The
    /// packager supplies the inventory after staging the native libraries.
    pub fn export_cli<T: Facet<'static>>(provider: &str, version: &str, alias: &str) -> Result<()> {
        let manifest = Self {
            protocol: PROTOCOL,
            provider: provider.to_owned(),
            version: version.to_owned(),
            mods: vec![ModDescriptor::from_cli::<T>(provider, &[alias])?],
            dependencies: BTreeMap::new(),
        };
        std::io::Write::write_all(&mut std::io::stdout().lock(), manifest.encode()?.as_bytes())?;
        Ok(())
    }

    pub fn encode(&self) -> Result<String> {
        self.validate()?;
        Ok(facet_json::to_string(self)?)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.len() <= 8 * 1024 * 1024,
            "CTMP resource exceeds size limit"
        );
        let manifest: Self = facet_json::from_str(std::str::from_utf8(bytes)?)?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.protocol == PROTOCOL,
            "unsupported CTMP protocol {}",
            self.protocol
        );
        ensure!(
            identifier(&self.provider) && !self.version.trim().is_empty(),
            "invalid provider identity"
        );
        ensure!(!self.mods.is_empty(), "no mods advertised");
        let mut files = BTreeSet::new();
        for (name, digest) in &self.dependencies {
            ensure!(
                identifier(name) && !name.ends_with('.') && files.insert(name.to_ascii_lowercase()),
                "invalid dependency name {name:?}"
            );
            ensure!(
                digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
                "invalid digest for {name}"
            );
        }
        let mut ids = BTreeSet::new();
        let mut definitions = BTreeMap::new();
        for descriptor in &self.mods {
            ensure!(
                identifier(&descriptor.id) && ids.insert(&descriptor.id),
                "invalid or duplicate mod ID {:?}",
                descriptor.id
            );
            for (id, thing) in &descriptor.things {
                ensure!(
                    id.split_once("::")
                        .is_some_and(|(owner, name)| identifier(owner) && !name.is_empty()),
                    "invalid Thing ID {id}"
                );
                if let Some(other) = definitions.insert(id, thing) {
                    ensure!(thing == other, "incompatible definitions for {id}");
                }
                for edge in thing.references() {
                    ensure!(
                        descriptor.things.contains_key(edge),
                        "missing Thing {edge} referenced by {id}"
                    );
                }
            }
            validate_commands(
                &descriptor.commands,
                &descriptor.things,
                0,
                &mut BTreeSet::new(),
            )
            .wrap_err_with(|| {
                format!(
                    "Validating commands in {}::{}",
                    self.provider, descriptor.id
                )
            })?;
        }
        Ok(())
    }
}

fn identifier(name: &str) -> bool {
    name.as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'-' | b'_' | b'.'))
}

fn validate_commands(
    commands: &[Command],
    types: &BTreeMap<String, Thing>,
    depth: usize,
    pages: &mut BTreeSet<String>,
) -> Result<()> {
    ensure!(depth <= 32, "command nesting exceeds CTMP limit");
    let mut names = BTreeMap::new();
    for command in commands {
        for name in command.spellings() {
            ensure!(
                !name.is_empty() && !name.contains(char::is_whitespace),
                "invalid spelling {name:?} for command {:?}",
                command.name
            );
            if let Some(previous) = names.insert(name, &command.name) {
                bail!(
                    "duplicate spelling {name:?} claimed by commands {previous:?} and {:?}",
                    command.name
                );
            }
        }
        if let Some(id) = &command.summary_type {
            ensure!(types.contains_key(id), "undeclared summary type {id}");
        }
        for (name, ty) in &command.controls {
            crate::CtmpControlMessage::Command {
                name: name.clone(),
                arguments_json: String::new(),
            }
            .validate()?;
            ensure!(
                !name.is_empty() && types.contains_key(ty),
                "invalid control {name}"
            );
        }
        if let Some(field) = &command.pipeline_text {
            ensure!(
                command.transport.as_deref() == Some(crate::CTMP_VOX_TRANSPORT)
                    && command.arguments.iter().any(|a| a.name == *field
                        && a.value_type == "String"
                        && a.required
                        && !a.repeatable
                        && !a.sensitive
                        && a.shell_default.is_none()
                        && a.accepted_values.is_empty()
                        && a.flags.is_empty()),
                "pipeline text requires a public positional String argument"
            );
        }
        if let Some(contract) = &command.contract {
            ensure!(
                types.contains_key(&contract.input),
                "missing input {}",
                contract.input
            );
            if let Output::Value(id) | Output::Stream(id) = &contract.output {
                ensure!(types.contains_key(id), "missing output {id}");
            }
            ensure!(
                matches!(contract.output, Output::Unavailable) || !contract.effects.is_empty(),
                "missing declared effects"
            );
        }
        if let Some(page) = &command.navigation {
            ensure!(
                identifier(&page.id) && pages.insert(page.id.clone()),
                "invalid or duplicate page ID"
            );
            ensure!(
                !page.label.trim().is_empty()
                    && page.label.chars().count() <= 120
                    && !page.label.contains(char::is_control)
                    && page.icon.chars().count() <= 16
                    && !page.icon.contains(char::is_control),
                "invalid page label or icon"
            );
            ensure!(
                command
                    .contract
                    .as_ref()
                    .is_some_and(|c| matches!(c.output, Output::Value(_))
                        && c.effects
                            .iter()
                            .all(|effect| *effect == cloud_terrastodon_registry::Effect::Read)),
                "page must reference a typed read operation"
            );
        }
        validate_commands(&command.children, types, depth + 1, pages)
            .wrap_err_with(|| format!("Checking subcommands of {:?}", command.name))?;
    }
    Ok(())
}
