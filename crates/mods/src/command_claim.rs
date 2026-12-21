use crate::Build;
use crate::Origin;
use cloud_terrastodon_ctmp::Command;

/// The namespace and command behind one reserved root or alias.
pub(crate) struct CommandClaim<'a> {
    pub build: &'a Build,
    pub owner: &'a str,
    pub command: &'a Command,
}

impl CommandClaim<'_> {
    pub fn describe(
        &self,
        spelling: &str,
        builtin_commands: &dyn Fn(&str, &str) -> Vec<String>,
    ) -> String {
        let manifest = &self.build.manifest;
        let mut heading = format!(
            "{}::{} (version {:?})",
            manifest.provider, self.owner, manifest.version,
        );
        if self.command.name != spelling {
            heading.push_str(&format!(
                " — {spelling:?} is an alias of {:?}",
                self.command.name
            ));
        }
        let mut paths = match self.build.origin {
            Origin::BuiltIn => builtin_commands(self.owner, spelling),
            _ => Vec::new(),
        };
        if paths.is_empty() {
            collect_paths(self.command, &self.command.name, &mut paths);
        }
        // One short alias can reserve an entire command family.
        let mut lines = paths
            .iter()
            .take(8)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n    ");
        if paths.len() > 8 {
            lines.push_str(&format!("\n    … and {} more", paths.len() - 8));
        }
        format!("{heading}\n    {lines}")
    }
}

fn collect_paths(command: &Command, path: &str, paths: &mut Vec<String>) {
    if let Some(contract) = &command.contract {
        paths.push(format!("{path} — {}", contract.input));
    } else if command.children.is_empty() {
        paths.push(path.to_owned());
    }
    for child in &command.children {
        collect_paths(child, &format!("{path} {}", child.name), paths);
    }
}
