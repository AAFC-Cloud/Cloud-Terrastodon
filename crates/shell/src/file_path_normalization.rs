use cloud_terrastodon_pathing::AppDir;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

pub(crate) fn absolute(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute(),
        r#"Use an absolute path, e.g. path join $(repo show) "Cargo.toml". Run 'tutor files' for examples."#
    );
    #[cfg(windows)]
    {
        use std::path::Prefix;
        let prefix = match path.components().next() {
            Some(Component::Prefix(prefix)) => prefix.kind(),
            _ => return Err(eyre!("Missing Windows path prefix")),
        };
        ensure!(
            matches!(
                prefix,
                Prefix::Disk(_)
                    | Prefix::VerbatimDisk(_)
                    | Prefix::UNC(..)
                    | Prefix::VerbatimUNC(..)
            ),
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
pub(crate) fn validate_directory_root(path: &Path, flag: &str) -> Result<()> {
    absolute(path)?;
    ensure!(
        !path.components().any(|part| part == Component::ParentDir),
        "permit {flag} cannot contain '..' components"
    );
    Ok(())
}

/// Resolve directory links once when accepting a rule, never while matching a request.
pub(crate) fn canonical_directory_root(path: &Path, flag: &str) -> Result<PathBuf> {
    validate_directory_root(path, flag)?;
    let directory = path
        .canonicalize()
        .wrap_err_with(|| format!("Resolving permit {flag} directory `{}`", path.display()))?;
    ensure!(
        directory.metadata()?.is_dir(),
        "permit {flag} requires a directory"
    );
    validate_directory_root(&directory, flag)?;
    identity(&directory)
}

pub(crate) fn validate_name_prefix(prefix: &str) -> Result<()> {
    ensure!(!prefix.is_empty(), "permit --name-prefix cannot be empty");
    ensure!(
        !prefix.contains(['/', '\\', '\0']),
        "permit --name-prefix cannot contain path separators or NUL"
    );
    ensure!(
        !matches!(prefix, "." | ".."),
        "permit --name-prefix cannot be '.' or '..'"
    );
    Ok(())
}

pub(crate) fn protect(path: &Path, store: &Path) -> Result<()> {
    let target = identity(path)?;
    let config = AppDir::Config.as_path_buf();
    for dir in [config.as_path(), store] {
        if dir.try_exists()? {
            let root = identity(&dir.canonicalize()?)?;
            ensure!(
                !target.starts_with(&root),
                "Generic file access to Cloud Terrastodon configuration is forbidden"
            );
        }
    }
    Ok(())
}
