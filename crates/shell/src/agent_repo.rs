use eyre::Result;
use eyre::ensure;
use std::path::Path;
use std::path::PathBuf;

pub(crate) fn git_root(path: &Path) -> Result<PathBuf> {
    let root = path.canonicalize()?;
    let git = root.join(".git");
    ensure!(
        git.is_file() || git.is_dir(),
        "Expected a Git checkout or worktree at {}",
        root.display()
    );
    Ok(root)
}

pub(crate) fn checkout(path: &Path) -> Result<PathBuf> {
    let root = path.canonicalize()?;
    ensure!(
        root.join("Cargo.toml").is_file()
            && root.join("crates/shell/src/lib.rs").is_file()
            && root.join("crates/ui_egui/src/lib.rs").is_file(),
        "Expected the Cloud Terrastodon workspace root"
    );
    Ok(root)
}

pub(crate) fn source(root: &Path, path: &Path, line: usize, count: usize) -> Result<String> {
    ensure!(
        line > 0 && (1..=300).contains(&count),
        "Use a positive line number and 1 to 300 lines"
    );
    ensure!(
        path.is_relative()
            && path
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
            && !path.to_string_lossy().contains(':'),
        "Use a checkout-relative source path"
    );
    let file = root.join(path).canonicalize()?;
    ensure!(
        file.starts_with(root.join("crates"))
            && file.extension().is_some_and(|e| e == "rs")
            && file.is_file(),
        "Only Rust sources under crates/ are available"
    );
    use std::io::BufRead;
    let mut text = String::new();
    for (i, value) in std::io::BufReader::new(std::fs::File::open(file)?)
        .lines()
        .enumerate()
        .skip(line - 1)
        .take(count)
    {
        use std::fmt::Write;
        writeln!(&mut text, "{}  {}", i + 1, value?)?;
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkout_requires_user_selection_and_confines_source_reads() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = crate::AgentApprovalStore::new(dir.path().to_owned());
        assert!(store.checkout().is_err());
        assert!(store.set_checkout(dir.path()).is_err());
        assert!(store.set_repo_location("sfm", dir.path()).is_err());
        let worktree = dir.path().join("example");
        std::fs::create_dir(&worktree)?;
        std::fs::write(
            worktree.join(".git"),
            "gitdir: ../main/.git/worktrees/example",
        )?;
        assert!(store.set_repo_location("../bad", &worktree).is_err());
        store.set_repo_location("sfm", &worktree)?;
        assert_eq!(store.repo_location("SFM")?, worktree.canonicalize()?);
        assert!(store.checkout().is_err());
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        store.set_checkout(&root)?;
        let selected = store.checkout()?;
        assert_eq!(
            source(&selected, Path::new("crates/shell/src/lib.rs"), 2, 3)?
                .lines()
                .count(),
            3
        );
        assert!(source(&selected, Path::new("../outside.rs"), 1, 1).is_err());
        assert!(source(&selected, Path::new("crates/shell/Cargo.toml"), 1, 1).is_err());
        Ok(())
    }
}
