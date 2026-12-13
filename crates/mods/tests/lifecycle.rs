#![cfg(windows)]
use cloud_terrastodon_ctmp::Command;
use cloud_terrastodon_ctmp::Manifest;
use cloud_terrastodon_ctmp::ModDescriptor;
use cloud_terrastodon_ctmp::PROTOCOL;
use cloud_terrastodon_ctmp::digest;
use cloud_terrastodon_mods::Build;
use cloud_terrastodon_mods::Change;
use cloud_terrastodon_mods::Origin;
use cloud_terrastodon_mods::Store;
use eyre::Result;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn descriptor(id: &str, command: &str, aliases: &[&str]) -> ModDescriptor {
    ModDescriptor {
        id: id.into(),
        commands: vec![Command::new(command, aliases)],
        things: BTreeMap::new(),
    }
}

fn host(root: &Path, version: &str) -> Result<Store> {
    Store::new(
        root.join("mods"),
        Build {
            origin: Origin::BuiltIn,
            digest: digest(version.as_bytes()),
            manifest: Manifest {
                protocol: PROTOCOL,
                provider: "ct".into(),
                version: version.into(),
                mods: vec![
                    descriptor("shell", "select", &["get"]),
                    descriptor("azure", "azure", &["az"]),
                ],
                dependencies: BTreeMap::new(),
            },
        },
    )
}

fn provider(path: &Path, command: &str) -> Result<Build> {
    fs::copy(std::env::current_exe()?, path)?;
    fs::write(path.with_file_name("test.dll"), b"ok")?;
    Manifest {
        protocol: PROTOCOL,
        provider: "sensors".into(),
        version: "1".into(),
        mods: vec![
            descriptor("weather", command, &["wx"]),
            descriptor("other", "custom", &["get"]),
        ],
        dependencies: BTreeMap::from([("test.dll".into(), digest(b"ok"))]),
    }
    .embed(path)?;
    Build::inspect(path)
}

#[test]
fn atomic_selection_replacement_and_racing_writers() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let root = temporary.path();
    let store = host(root, "A")?;
    let shell = format!("shell@{}", digest(b"A"));
    let azure = format!("azure@{}", digest(b"A"));
    assert!(store.snapshot()?.active().next().is_none());
    let file = root.join("example.exe");
    let external = provider(&file, "weather")?;
    let other = external.key("other");
    let weather = external.key("weather");
    store.add(&file, true, Some(&external.digest))?;
    std::thread::scope(|s| -> Result<()> {
        let left = s.spawn(|| store.change(&[Change::Permit(shell.clone())]));
        let right = s.spawn(|| store.change(&[Change::Permit(azure.clone())]));
        left.join().unwrap()?;
        right.join().unwrap()?;
        Ok(())
    })?;
    let before = store.change(&[
        Change::Activate(shell.clone()),
        Change::Activate(azure.clone()),
    ])?;
    let rejected = store
        .change(&[
            Change::Permit(weather.clone()),
            Change::Activate(weather.clone()),
            Change::Permit(other.clone()),
            Change::Activate(other.clone()),
        ])
        .unwrap_err()
        .to_string();
    assert!(
        rejected.contains("shell") && rejected.contains("other") && rejected.contains("get"),
        "{rejected}"
    );
    fs::write(root.join("mods/interrupted.tmp"), b"not a catalogue")?;
    assert_eq!(host(root, "A")?.snapshot()?.catalogue, before.catalogue);
    let after = store.change(&[
        Change::Deactivate(shell.clone()),
        Change::Permit(other.clone()),
        Change::Activate(other.clone()),
    ])?;
    assert!(after.row(&other)?.active);
    assert!(!after.row(&shell)?.selected);
    assert!(after.row(&shell)?.permitted);
    assert!(!host(root, "B")?.snapshot()?.row(&azure)?.active);
    Ok(())
}

#[test]
fn changed_files_suspend_exact_restoration_and_revocation_survive_restart() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let root = temporary.path();
    let store = host(root, "A")?;
    let file = root.join("station.exe");
    let a = provider(&file, "station")?;
    let key = a.key("weather");
    store.add(&file, true, None)?;
    store.change(&[Change::Permit(key.clone()), Change::Activate(key.clone())])?;
    let dll = file.with_file_name("test.dll");
    fs::write(&dll, b"changed")?;
    let suspended = store.snapshot()?;
    assert!(suspended.row(&key)?.selected && !suspended.row(&key)?.present);
    fs::write(&dll, b"ok")?;
    let original = fs::read(&file)?;
    let b = provider(&file, "forecast")?;
    let new = b.key("weather");
    let snapshot = store.discover_in(vec![])?;
    assert!(!snapshot.row(&key)?.active && !snapshot.row(&new)?.permitted);
    assert!(store.add(&file, true, Some(&a.digest)).is_err());
    fs::write(&file, &original)?;
    assert!(host(root, "A")?.snapshot()?.row(&key)?.active);
    store.change(&[Change::Revoke(key.clone())])?;
    fs::write(&file, b"invalid")?;
    assert!(!store.snapshot()?.row(&key)?.present);
    fs::write(file, original)?;
    assert!(!store.snapshot()?.row(&key)?.active);
    Ok(())
}

#[test]
fn managed_version_survives_changes_and_never_falls_back() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let root = temporary.path();
    let store = host(root, "A")?;
    let file = root.join("station.exe");
    let key = provider(&file, "station")?.key("weather");
    store.add(&file, false, None)?;
    store.change(&[Change::Permit(key.clone()), Change::Activate(key.clone())])?;
    let other = provider(&file, "forecast")?.key("weather");
    assert!(store.discover_in(vec![])?.row(&key)?.active);
    let snapshot = store.change(&[
        Change::Permit(other.clone()),
        Change::Activate(other.clone()),
    ])?;
    assert!(snapshot.row(&key)?.permitted && !snapshot.row(&key)?.selected);
    fs::write(&file, b"invalid")?;
    assert!(store.snapshot()?.active().next().is_none());
    store.change(&[Change::Deactivate(other.clone())])?;
    assert!(!store.snapshot()?.row(&other)?.selected);
    Ok(())
}
