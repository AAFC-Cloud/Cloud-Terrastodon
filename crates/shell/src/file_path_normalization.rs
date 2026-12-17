use cloud_terrastodon_pathing::AppDir;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::path::Path;
use std::path::PathBuf;

pub(crate) fn absolute(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute(),
        r#"Use an absolute path, e.g. path join $(repo show) "Cargo.toml". Run 'tutor files' for examples."#
    );
    #[cfg(windows)]
    {
        use std::path::Component;
        use std::path::Prefix;
        ensure!(
            matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)|Prefix::UNC(..)|Prefix::VerbatimUNC(..))),
            "Expected a disk or UNC path"
        );
        for c in path.components() {
            if let Component::Normal(part) = c {
                let name = part
                    .to_str()
                    .ok_or_else(|| eyre!("Invalid path encoding"))?;
                ensure!(
                    !name.contains([':', '/']) && !name.ends_with(['.', ' ']),
                    "Ambiguous Windows path component"
                );
            }
        }
    }
    Ok(())
}
/// canonicalize uses the final handle path on Windows, resolving junctions and short names.
/// Keep the OS path intact for opening and fold only the authorization identity.
pub(crate) fn identity(path: &Path) -> Result<PathBuf> {
    let text = path
        .to_str()
        .ok_or_else(|| eyre!("Invalid path encoding"))?;
    #[cfg(windows)]
    {
        let text = text.to_lowercase();
        if let Some(unc) = text.strip_prefix(r"\\?\unc\") {
            return Ok(format!(r"\\{unc}").into());
        }
        Ok(text.strip_prefix(r"\\?\").unwrap_or(&text).into())
    }
    #[cfg(not(windows))]
    Ok(text.into())
}
pub(crate) fn protect(path: &Path, store: Option<&Path>) -> Result<()> {
    let target = identity(path)?;
    let config = AppDir::Config.as_path_buf();
    for dir in std::iter::once(config.as_path()).chain(store) {
        if dir.try_exists()? {
            let root = identity(&dir.canonicalize()?)?;
            ensure!(
                !target.starts_with(&root),
                "Generic writes to Cloud Terrastodon configuration are forbidden"
            );
        }
    }
    Ok(())
}
