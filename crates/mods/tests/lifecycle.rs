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
fn added_on_is_required_and_legacy_permits_are_purged() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let store = host(root, "A")?;
    let file = root.join("example.exe");
    let a = provider(&file, "weather")?;
    let key = a.key("weather");
    let first = store.add(&file, true, None)?.row(&key)?.added_on;
    let store = host(root, "A")?;
    assert_eq!(store.add(&file, true, None)?.row(&key)?.added_on, first);
    let b = provider(&file, "forecast")?;
    let discovered = store.discover_in(vec![])?;
    let newer = discovered.row(&b.key("weather"))?;
    assert_eq!(newer.version, discovered.row(&key)?.version);
    assert!(newer.added_on > first);
    assert_eq!(discovered.row(&key)?.added_on, first);

    let shell = format!("shell@{}", digest(b"A"));
    let weather = b.key("weather");
    store.change(&[
        Change::Permit(shell.clone()),
        Change::Activate(shell.clone()),
        Change::Permit(weather.clone()),
        Change::Activate(weather.clone()),
    ])?;
    let path = root.join("mods/catalogue.json");
    let data = fs::read_to_string(&path)?;
    // Remove only the host shell date, leaving other dated registrations intact.
    let start = data.find(&format!("\"{shell}\":\"")).unwrap();
    let end = start + shell.len() + 4;
    let end = end + data[end..].find('"').unwrap() + 1;
    let partial = if data[end..].starts_with(',') {
        format!("{}{}", &data[..start], &data[end + 1..])
    } else {
        format!("{}{}", &data[..start - 1], &data[end..])
    };
    fs::write(&path, partial)?;
    let snapshot = store.snapshot()?;
    assert!(!snapshot.row(&shell)?.permitted);
    assert!(!snapshot.row(&shell)?.selected);
    assert!(snapshot.row(&weather)?.active);
    assert_eq!(snapshot.row(&weather)?.added_on, newer.added_on);
    assert_eq!(snapshot.row(&key)?.added_on, first);

    // The original catalogue format had removed keys and no date index.
    let start = data.find("\"added_on\":{").unwrap();
    let end = start + data[start..].find("},").unwrap() + 2;
    fs::write(
        &path,
        format!("{}\"removed\":[],{}", &data[..start], &data[end..]),
    )?;
    let snapshot = store.snapshot()?;
    assert_eq!(snapshot.rows.len(), 2);
    assert!(snapshot.rows.iter().all(|r| !r.permitted && !r.selected));
    assert!(!fs::read_to_string(&path)?.contains(&b.digest));
    assert!(file.exists());
    let again = store.add(&file, true, None)?;
    assert!(!again.row(&weather)?.permitted);
    assert!(!again.row(&weather)?.selected);
    Ok(())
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
        rejected.contains("ct::shell")
            && rejected.contains("sensors::other")
            && rejected.contains("\"get\" is an alias of \"select\"")
            && rejected.contains("\"get\" is an alias of \"custom\""),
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

#[test]
fn remove_only_absent_builtins_and_report_copy_progress() -> Result<()> {
    let root = tempfile::tempdir()?;
    let old = host(root.path(), "before")?;
    let key = format!("shell@{}", digest(b"before"));
    old.change(&[Change::Permit(key.clone()), Change::Activate(key.clone())])?;
    let current = host(root.path(), "after")?;
    let live = format!("shell@{}", digest(b"after"));
    assert!(
        current
            .change(&[Change::Remove(key.clone()), Change::Remove(live.clone())])
            .is_err()
    );
    assert!(!current.snapshot()?.row(&key)?.present);
    current.change(&[Change::Remove(key.clone())])?;
    let snapshot = current.snapshot()?;
    assert!(snapshot.row(&key).is_err() && snapshot.row(&live)?.present);
    assert!(
        snapshot
            .row(&format!("azure@{}", digest(b"before")))
            .is_ok()
    );
    let exe = root.path().join("provider.exe");
    let build = provider(&exe, "weather")?;
    let mut copies = vec![];
    current.add_with_progress(&exe, false, Some(&build.digest), |progress| {
        if progress.phase == "Copying files" {
            copies.push(progress.clone());
        }
    })?;
    let last = copies.last().unwrap();
    assert_eq!((last.files, last.total_files), (2, 2));
    assert_eq!(last.bytes, exe.metadata()?.len() + 2);
    assert_eq!(last.bytes, last.total_bytes);
    assert!(
        copies
            .windows(2)
            .all(|p| p[0].bytes <= p[1].bytes && p[0].files <= p[1].files)
    );
    assert!(copies.iter().any(|p| p.files == 0 && p.bytes > 0));
    Ok(())
}

#[test]
fn executable_overlay_is_covered_by_streamed_integrity_check() -> Result<()> {
    use std::io::Write;
    let directory = tempfile::tempdir()?;
    let executable = directory.path().join("provider.exe");
    let build = provider(&executable, "weather")?;
    build.verify("")?;
    fs::OpenOptions::new()
        .append(true)
        .open(&executable)?
        .write_all(b"modified overlay")?;
    assert_eq!(Manifest::inspect_file(&executable)?, build.manifest);
    assert!(build.verify("").is_err());
    Ok(())
}

#[test]
fn attention_tracks_external_updates_and_prune_removes_only_unselected_absent_builds() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let old_host = host(root, "A")?;
    let shell_a = format!("shell@{}", digest(b"A"));
    let azure_a = format!("azure@{}", digest(b"A"));
    old_host.change(&[
        Change::Permit(shell_a.clone()),
        Change::Activate(shell_a.clone()),
        Change::Permit(azure_a.clone()),
    ])?;

    let exe = root.join("station.exe");
    let build_v1 = provider(&exe, "station")?;
    let weather_v1 = build_v1.key("weather");
    old_host.add(&exe, true, None)?;
    old_host.change(&[
        Change::Permit(weather_v1.clone()),
        Change::Activate(weather_v1.clone()),
    ])?;

    // Rebuild the host and the in-place external executable without running discover yet.
    let new_host = host(root, "B")?;
    let build_v2 = provider(&exe, "forecast")?;
    let weather_v2 = build_v2.key("weather");

    let before_discover = new_host.snapshot()?;
    let summary = before_discover.attention();
    assert!(summary.needs_update());
    assert_eq!(summary.builtin_updates, 1);
    assert_eq!(summary.external_updates, 0);
    assert_eq!(summary.missing_selected_external, 1);
    // `azure@A` and `other@v1` are unselected and absent; `shell@A` and `weather@v1` stay selected.
    assert_eq!(summary.prunable_builds, 2);

    // Pruning before updating removes unselected absent rows without losing selected pending updates.
    let after_early_prune = new_host.prune()?;
    assert!(after_early_prune.row(&azure_a).is_err());
    assert!(after_early_prune.row(&build_v1.key("other")).is_err());
    assert!(after_early_prune.row(&shell_a)?.selected);
    assert!(after_early_prune.row(&weather_v1)?.selected);
    assert_eq!(after_early_prune.attention().builtin_updates, 1);
    assert_eq!(after_early_prune.attention().missing_selected_external, 1);
    assert_eq!(after_early_prune.attention().prunable_builds, 0);

    // Discover finds the rebuilt external executable; attention shifts from missing to update-ready.
    let discovered = new_host.discover_in(vec![])?;
    let after_discover = discovered.attention();
    assert_eq!(after_discover.external_updates, 1);
    assert_eq!(after_discover.missing_selected_external, 0);
    let pairs = discovered.external_updates();
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].0.key, weather_v1);
    assert_eq!(pairs[0].1.key, weather_v2);

    // Switching the selected external mod and built-in makes the old builds prunable.
    let shell_b = format!("shell@{}", digest(b"B"));
    new_host.change(&[
        Change::Deactivate(shell_a.clone()),
        Change::Permit(shell_b.clone()),
        Change::Activate(shell_b.clone()),
        Change::Deactivate(weather_v1.clone()),
        Change::Permit(weather_v2.clone()),
        Change::Activate(weather_v2.clone()),
    ])?;
    let after_update = new_host.snapshot()?;
    assert!(!after_update.attention().needs_update());
    assert_eq!(after_update.attention().prunable_builds, 2);

    let pruned = new_host.prune()?;
    assert_eq!(pruned.attention().prunable_builds, 0);
    assert!(pruned.row(&shell_a).is_err());
    assert!(pruned.row(&weather_v1).is_err());
    pruned.require_active(&shell_b)?;
    pruned.require_active(&weather_v2)?;
    Ok(())
}

#[test]
fn snapshot_arc_caches_clean_and_stale_external_builds_until_files_or_catalogue_change()
-> Result<()> {
    use std::sync::Arc;

    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let store = host(root, "A")?;
    let file = root.join("station.exe");
    let build_v1 = provider(&file, "station")?;
    let key = build_v1.key("weather");
    let original_bytes = fs::read(&file)?;
    store.add(&file, true, None)?;

    let first = store.snapshot_arc()?;
    let second = store.snapshot_arc()?;
    assert!(Arc::ptr_eq(&first, &second));
    assert!(first.row(&key)?.present);

    // Rebuild the external executable in place without running discover.
    let _build_v2 = provider(&file, "forecast")?;
    let rebuilt_first = store.snapshot_arc()?;
    let rebuilt_second = store.snapshot_arc()?;
    assert!(!rebuilt_first.row(&key)?.present);
    assert!(!Arc::ptr_eq(&first, &rebuilt_first));
    assert!(Arc::ptr_eq(&rebuilt_first, &rebuilt_second));

    // Restoring the original executable invalidates the cached observation immediately.
    fs::write(&file, &original_bytes)?;
    let restored = store.snapshot_arc()?;
    assert!(restored.row(&key)?.present);
    assert!(!Arc::ptr_eq(&rebuilt_first, &restored));

    // An out-of-band catalogue update through another Store handle invalidates the cache.
    host(root, "A")?.change(&[Change::Permit(key.clone())])?;
    let after_external_write = store.snapshot_arc()?;
    assert!(after_external_write.row(&key)?.permitted);
    assert!(!Arc::ptr_eq(&restored, &after_external_write));
    Ok(())
}
