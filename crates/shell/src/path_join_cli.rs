use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::path::Component;
use std::path::PathBuf;
#[derive(Facet)]
pub struct PathJoinArgs {
    #[facet(figue::positional)]
    pub base: PathBuf,
    #[facet(figue::positional)]
    pub segments: Vec<PathBuf>,
}
impl PathJoinArgs {
    pub(crate) fn invoke(&self, input: Option<CliOutput>) -> Result<CliOutput> {
        ensure!(
            !self.segments.is_empty(),
            "path join requires at least one segment"
        );
        let mut path = if self.base.as_os_str() == "$_" {
            let v = input
                .as_ref()
                .and_then(CliOutput::peek_facet)
                .ok_or_else(|| eyre!("Expected a base path"))?;
            if let Ok(p) = v.get::<PathBuf>() {
                p.clone()
            } else {
                PathBuf::from(v.as_str().ok_or_else(|| eyre!("Expected path text"))?)
            }
        } else {
            self.base.clone()
        };
        for s in &self.segments {
            ensure!(
                !s.has_root() && !matches!(s.components().next(), Some(Component::Prefix(_))),
                "Expected relative path segment"
            );
            path.push(s);
        }
        let mut normalized = PathBuf::new();
        for c in path.components() {
            match c {
                Component::CurDir => {}
                Component::ParentDir if normalized.file_name().is_some() => {
                    normalized.pop();
                }
                Component::ParentDir if normalized.has_root() => {}
                _ => normalized.push(c),
            }
        }
        let output = CliOutput::facet(normalized);
        Ok(if let Some(input) = input {
            output.with_provenance(input.provenance().clone())
        } else {
            output
        })
    }
}
cloud_terrastodon_registry::register_thing!(PathJoinArgs);
cloud_terrastodon_registry::register_agent_command!(PathJoinArgs,ask_by_default:false,effects=[]);
