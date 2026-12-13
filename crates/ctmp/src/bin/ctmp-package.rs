//! Builder only. Run on a trusted, freshly linked staging copy before signing.
//! Usage: ctmp-package <staged.exe> [adjacent-runtime.dll ...]
#[cfg(windows)]
fn main() -> eyre::Result<()> {
    use cloud_terrastodon_ctmp::Manifest;
    use cloud_terrastodon_ctmp::file_digest;
    use eyre::ensure;
    use eyre::eyre;
    use std::path::Path;
    use std::process::Command;

    let mut args = std::env::args_os().skip(1);
    let executable = args
        .next()
        .ok_or_else(|| eyre!("expected a trusted staging executable"))?;
    let path = Path::new(&executable).canonicalize()?;
    let directory = path
        .parent()
        .ok_or_else(|| eyre!("missing staging directory"))?;
    let export = Command::new(&path).arg("--ctmp-export").output()?;
    ensure!(
        export.status.success(),
        "registry export failed: {}",
        String::from_utf8_lossy(&export.stderr)
    );
    let mut manifest = Manifest::decode(&export.stdout)?;
    for dependency in args {
        let name = dependency
            .to_str()
            .ok_or_else(|| eyre!("non-UTF-8 dependency"))?;
        ensure!(
            Path::new(name).file_name() == Some(&dependency),
            "expected an adjacent dependency name"
        );
        ensure!(
            name.to_ascii_lowercase().ends_with(".dll"),
            "expected a DLL"
        );
        let hash = file_digest(&directory.join(name))?;
        ensure!(
            manifest
                .dependencies
                .insert(name.to_owned(), hash)
                .is_none(),
            "duplicate dependency {name}"
        );
    }
    manifest.verify_dependencies(directory)?;
    manifest.embed(&path)?;
    println!(
        "Packaged {} {} ({})",
        manifest.provider,
        manifest.version,
        file_digest(&path)?
    );
    Ok(())
}

#[cfg(not(windows))]
fn main() -> eyre::Result<()> {
    eyre::bail!("CTMP PE packaging requires a Windows build host");
}
