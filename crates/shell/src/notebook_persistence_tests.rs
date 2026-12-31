use crate::NotebookCellDisclosure;
use crate::NotebookCellId;
use crate::NotebookCellKind;
use crate::NotebookCellResult;
use crate::NotebookDataChange;
use crate::NotebookDataCursor;
use crate::NotebookEventKind;
use crate::NotebookId;
use crate::NotebookPersistenceArgs;
use crate::NotebookStore;
use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin::Agent;
use cloud_terrastodon_execution::ExecutionOrigin::User;
use eyre::Result;
use facet::Facet;
use std::fs;
use std::sync::Arc;
use std::sync::Barrier;
use teamy_cancellation::CancellationToken;
use tempfile::tempdir;

#[test]
fn missing_decoder_is_reported_without_losing_unrelated_values() -> Result<()> {
    use crate::notebook_local_data::NotebookLocalData;
    use crate::saved_notebook_value::SavedNotebookValue;
    use cloud_terrastodon_azure::ArbitraryJson;
    use cloud_terrastodon_ctmp::digest;
    use cloud_terrastodon_registry::RegisteredShape;

    #[derive(Facet)]
    struct RemovedNotebookType;

    let dir = tempdir()?;
    let store = NotebookStore::new(dir.path().join("notebooks"));
    let id = store.create("Unknown decoder", User)?.id;
    let mut writer = NotebookDataCursor::default();
    for name in ["available", "unavailable"] {
        store.append_with_values(
            id,
            User,
            NotebookEventKind::SaveVariable {
                name: name.into(),
                enabled: true,
            },
            &[binding(name, 17)?],
            &mut writer,
        )?;
    }
    let path = store.data_path(id);
    let mut data: NotebookLocalData = facet_json::from_slice(&fs::read(&path)?)?;
    assert_eq!(data.payloads.len(), 1);
    // Simulate an application build that used to register another payload type.
    let missing = ArbitraryJson::try_from_facet(&SavedNotebookValue::Typed {
        shape: RegisteredShape::from_shape(RemovedNotebookType::SHAPE),
        json: ArbitraryJson::from_text("private-output"),
    })?;
    let key = digest(missing.as_ref().as_bytes());
    data.variables.get_mut("unavailable").unwrap().payload = key.clone();
    data.payloads.insert(key, missing);
    fs::write(&path, facet_json::to_string(&data)?)?;

    let restored = store.restore_values(&store.snapshot(id, None)?)?;
    assert_eq!(read(&store, id, "available")?, Some(17));
    assert!(restored.get("unavailable").is_none());
    assert_eq!(restored.restore_errors.len(), 1);
    assert!(restored.restore_errors[0].contains("Variable unavailable"));
    assert!(!restored.restore_errors[0].contains("private-output"));
    Ok(())
}
fn cell(store: &NotebookStore, id: NotebookId) -> Result<NotebookCellId> {
    let cell_id = NotebookCellId::new();
    store.append_event(
        id,
        User,
        NotebookEventKind::CellInserted {
            cell_id,
            index: 0,
            kind: NotebookCellKind::Code,
            name: None,
            source: "echo input".into(),
            disclosure: NotebookCellDisclosure::Private,
        },
    )?;
    Ok(cell_id)
}

fn assignment(id: NotebookId, cell: NotebookCellId, value: u64) -> Result<NotebookDataChange> {
    let mut vars = ShellVariables::default();
    vars.set("shared", CliOutput::facet(value))?;
    vars.notebook_outputs.record(
        id,
        cell,
        None,
        "echo input",
        NotebookCellResult::Success(CliOutput::facet(value)),
    );
    Ok(NotebookDataChange::cell(
        id,
        cell,
        "echo input",
        &vars,
        &["shared".into()],
    ))
}

fn binding(name: &str, value: u64) -> Result<NotebookDataChange> {
    let mut vars = ShellVariables::default();
    vars.set(name, CliOutput::facet(value))?;
    Ok(NotebookDataChange::variable(name.into(), &vars))
}

fn read(store: &NotebookStore, id: NotebookId, name: &str) -> Result<Option<u64>> {
    let vars = store.restore_values(&store.snapshot(id, None)?)?;
    let Some(value) = vars.get(name) else {
        return Ok(None);
    };
    Ok(Some(*value.peek_facet().unwrap().get::<u64>()?))
}

#[test]
fn concurrent_writers_merge_unrelated_bindings_and_reject_delayed_clears() -> Result<()> {
    let dir = tempdir()?;
    let store = NotebookStore::new(dir.path().join("notebooks"));
    let id = store.create("Concurrent", User)?.id;
    for name in ["a", "b"] {
        store.append_event(
            id,
            User,
            NotebookEventKind::SaveVariable {
                name: name.into(),
                enabled: true,
            },
        )?;
    }
    let race = |names: [&str; 2]| -> Result<usize> {
        let gate = Barrier::new(2);
        let save = |name: &str| -> Result<()> {
            let mut cursor = NotebookDataCursor::new(store.data_status(id)?);
            let changes = [binding(name, 27)?];
            gate.wait();
            store.save_changes(id, &changes, &mut cursor)?;
            Ok(())
        };
        Ok(std::thread::scope(|scope| {
            let a = scope.spawn(|| save(names[0]));
            let b = scope.spawn(|| save(names[1]));
            [a.join().unwrap(), b.join().unwrap()]
                .into_iter()
                .filter(Result::is_ok)
                .count()
        }))
    };
    assert_eq!(race(["a", "b"])?, 2);
    assert_eq!(read(&store, id, "a")?, Some(27));
    assert_eq!(read(&store, id, "b")?, Some(27));
    let observed = store.data_status(id)?;
    assert_eq!(race(["a", "a"])?, 1);
    let before = fs::read(store.data_path(id))?;
    let mut stale = NotebookDataCursor::new(observed);
    for change in [
        NotebookDataChange::Clear,
        NotebookDataChange::ClearVariable("a".into()),
        NotebookDataChange::Rename {
            from: "a".into(),
            to: "other".into(),
            value: Box::new(CliOutput::facet(27_u64)),
        },
        binding("a", 19)?,
    ] {
        assert!(store.save_changes(id, &[change], &mut stale).is_err());
        assert_eq!(fs::read(store.data_path(id))?, before);
    }
    // This writer may update b, but doing so cannot acknowledge the competing write to a.
    store.save_changes(id, &[binding("b", 8)?], &mut stale)?;
    assert!(
        store
            .save_changes(id, &[binding("a", 8)?], &mut stale)
            .is_err()
    );
    assert!(
        store
            .save_changes(id, &[NotebookDataChange::Clear], &mut stale)
            .is_err()
    );
    let mut owner = NotebookDataCursor::new(store.data_status(id)?);
    store.save_changes(id, &[NotebookDataChange::Clear], &mut owner)?;
    assert!(
        store
            .save_changes(id, &[binding("b", 7)?], &mut stale)
            .is_err()
    );
    assert_eq!(read(&store, id, "b")?, None);
    Ok(())
}

#[test]
fn indirect_invalidation_rejects_a_delayed_assignment() -> Result<()> {
    let dir = tempdir()?;
    let store = NotebookStore::new(dir.path().join("notebooks"));
    let id = store.create("Producer", User)?.id;
    let producer = cell(&store, id)?;
    let other = cell(&store, id)?;
    let mut current = NotebookDataCursor::default();
    store.append_with_values(
        id,
        User,
        NotebookEventKind::SaveResults {
            cells: vec![producer, other],
            enabled: true,
        },
        &[assignment(id, producer, 10)?],
        &mut current,
    )?;
    let mut stale = NotebookDataCursor::new(store.data_status(id)?);
    store.save_changes(id, &[NotebookDataChange::ClearCell(producer)], &mut current)?;
    let before = fs::read(store.data_path(id))?;
    // The second cell has never been saved. It still conflicts on "shared".
    assert!(
        store
            .save_changes(id, &[assignment(id, other, 12)?], &mut stale)
            .is_err()
    );
    assert_eq!(fs::read(store.data_path(id))?, before);
    assert_eq!(read(&store, id, "shared")?, None);
    Ok(())
}

#[test]
fn readers_share_the_journal_and_create_no_roaming_lock_files() -> Result<()> {
    let dir = tempdir()?;
    let store = NotebookStore::new(dir.path().join("notebooks"));
    let id = store.create("Concurrent reads", User)?.id;
    let journal = fs::File::open(store.notebook_path(id))?;
    journal.lock_shared()?;
    let snapshot = store.snapshot(id, None)?;
    store.restore_values(&snapshot)?;
    store.list()?;
    assert_eq!(
        fs::read_dir(store.directory())?
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_file())
            .count(),
        1
    );
    drop(journal);
    store.delete(id, snapshot.revision)?;
    assert!(!store.notebook_path(id).exists());
    assert!(store.snapshot(id, None).is_err());
    assert!(!store.directory().join(format!("{id}.lock")).exists());
    Ok(())
}

#[cfg(windows)]
#[test]
fn failed_replacement_rolls_back_the_journal_and_can_be_retried() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;

    let dir = tempdir()?;
    let store = NotebookStore::new(dir.path().join("notebooks"));
    let id = store.create("Sharing violation", User)?.id;
    let mut writer = NotebookDataCursor::default();
    store.append_with_values(
        id,
        User,
        NotebookEventKind::SaveVariable {
            name: "a".into(),
            enabled: true,
        },
        &[binding("a", 1)?],
        &mut writer,
    )?;
    let journal = fs::read(store.notebook_path(id))?;
    let data = fs::read(store.data_path(id))?;
    let block_replace = fs::OpenOptions::new()
        .read(true)
        .share_mode(1) // FILE_SHARE_READ only. Reads succeed, replacement is denied.
        .open(store.data_path(id))?;
    let before = writer.status().generation;
    let save = |cursor: &mut NotebookDataCursor| {
        store.append_with_values(
            id,
            User,
            NotebookEventKind::SaveVariable {
                name: "b".into(),
                enabled: true,
            },
            &[binding("b", 2)?],
            cursor,
        )
    };
    let error = save(&mut writer).unwrap_err();
    assert!(format!("{error:#}").contains("Replacing local notebook data"));
    assert_eq!(writer.status().generation, before);
    assert_eq!(fs::read(store.notebook_path(id))?, journal);
    assert_eq!(fs::read(store.data_path(id))?, data);
    drop(block_replace);
    save(&mut writer)?;
    assert_eq!(writer.status().generation, before + 1);
    assert_eq!(read(&store, id, "a")?, Some(1));
    assert_eq!(read(&store, id, "b")?, Some(2));
    assert_eq!(store.snapshot(id, None)?.saved_variables, ["a", "b"]);
    Ok(())
}

#[test]
fn last_assignment_wins_across_cell_order_edits_and_notebooks() -> Result<()> {
    let dir = tempdir()?;
    let store = NotebookStore::new(dir.path().join("notebooks"));
    let id = store.create("First", User)?.id;
    let last = cell(&store, id)?;
    let first = cell(&store, id)?;
    let unsaved = cell(&store, id)?;
    store.append_event(
        id,
        User,
        NotebookEventKind::SaveResults {
            cells: vec![first, last],
            enabled: true,
        },
    )?;
    let mut cursor = NotebookDataCursor::default();
    let mut run =
        |writer, value| store.save_changes(id, &[assignment(id, writer, value)?], &mut cursor);
    run(last, 2)?;
    run(first, 1)?;
    assert_eq!(read(&store, id, "shared")?, Some(1));
    run(unsaved, 3)?;
    assert_eq!(read(&store, id, "shared")?, None);
    run(last, 4)?;
    store.append_event(
        id,
        User,
        NotebookEventKind::CellUpdated {
            cell_id: last,
            source: "echo changed".into(),
            name: None,
        },
    )?;
    assert_eq!(read(&store, id, "shared")?, None);
    let other = store.create("Second", User)?.id;
    store.append_with_values(
        other,
        User,
        NotebookEventKind::SaveVariable {
            name: "shared".into(),
            enabled: true,
        },
        &[binding("shared", 8)?],
        &mut NotebookDataCursor::default(),
    )?;
    // Reload after the independent edit invalidated the prior writer.
    let mut cursor = NotebookDataCursor::new(store.data_status(id)?);
    let mut run =
        |writer, value| store.save_changes(id, &[assignment(id, writer, value)?], &mut cursor);
    run(first, 5)?;
    let mut delayed = NotebookDataCursor::new(store.data_status(id)?);
    run(first, 6)?;
    assert!(
        store
            .save_changes(id, &[NotebookDataChange::ClearCell(first)], &mut delayed)
            .is_err()
    );
    assert_eq!(read(&store, id, "shared")?, Some(6));
    store.append_event(id, User, NotebookEventKind::CellRemoved { cell_id: first })?;
    assert_eq!(read(&store, id, "shared")?, None);
    assert_eq!(read(&store, other, "shared")?, Some(8));
    Ok(())
}

#[test]
fn failed_preparation_keeps_the_reviewed_revision_and_prior_data() -> Result<()> {
    #[derive(Facet)]
    struct Unsupported(u64);
    let dir = tempdir()?;
    let store = NotebookStore::new(dir.path().join("notebooks"));
    let id = store.create("Failure", User)?.id;
    let mut cursor = NotebookDataCursor::default();
    store.append_with_values(
        id,
        User,
        NotebookEventKind::SaveVariable {
            name: "kept".into(),
            enabled: true,
        },
        &[binding("kept", 8)?],
        &mut cursor,
    )?;
    let before = store.snapshot(id, None)?;
    let bytes = fs::read(store.data_path(id))?;
    let mut vars = ShellVariables::default();
    vars.set("unsupported", CliOutput::facet(Unsupported(3)))?;
    let result = store.append_with_values(
        id,
        User,
        NotebookEventKind::SaveVariable {
            name: "unsupported".into(),
            enabled: true,
        },
        &[NotebookDataChange::variable("unsupported".into(), &vars)],
        &mut cursor,
    );
    assert!(result.is_err());
    assert_eq!(store.snapshot(id, None)?, before);
    assert_eq!(fs::read(store.data_path(id))?, bytes);
    assert!(!store.directory().join(format!("{id}.lock")).exists());
    Ok(())
}

#[tokio::test]
async fn standalone_policy_and_clear_are_human_only() -> Result<()> {
    let dir = tempdir()?;
    let store = NotebookStore::new(dir.path().join("notebooks"));
    let id = store.create("User", User)?.id;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let user = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let agent = user.with_origin(Agent);
            let mut args = NotebookPersistenceArgs {
                notebook: id,
                cell: None,
                variable: Some("  x  ".into()),
                save: false,
                forget: false,
                clear: false,
            };
            assert!(args.clone().invoke(&store, &agent).is_err());
            args.save = true;
            assert!(args.clone().invoke(&store, &agent).is_err());
            assert!(store.snapshot(id, None)?.saved_variables.is_empty());
            args.clone().invoke(&store, &user)?.into_result()?;
            store.save_changes(id, &[binding("x", 8)?], &mut NotebookDataCursor::default())?;
            args.save = false;
            args.clear = true;
            assert!(args.clone().invoke(&store, &agent).is_err());
            assert_eq!(read(&store, id, "x")?, Some(8));
            args.invoke(&store, &user)?.into_result()?;
            assert_eq!(read(&store, id, "x")?, None);
            assert_eq!(store.snapshot(id, None)?.saved_variables, ["x"]);
            eyre::Ok(())
        })
        .await
}

#[test]
fn unset_forgets_the_binding_until_a_fresh_assignment() -> Result<()> {
    let dir = tempdir()?;
    let store = NotebookStore::new(dir.path().join("notebooks"));
    let id = store.create("Unset", User)?.id;
    let producer = cell(&store, id)?;
    let mut writer = NotebookDataCursor::default();
    store.append_with_values(
        id,
        User,
        NotebookEventKind::SaveVariable {
            name: "shared".into(),
            enabled: true,
        },
        &[binding("shared", 3)?],
        &mut writer,
    )?;
    let snapshot = store.snapshot(id, None)?;
    let mut vars = store.restore_values(&snapshot)?;
    assert!(vars.unset("shared"));
    vars.notebook_outputs.record(
        id,
        producer,
        None,
        "echo input",
        NotebookCellResult::Success(CliOutput::facet(())),
    );
    let assigned = vars.changed_bindings().cloned().collect::<Vec<_>>();
    let unset = NotebookDataChange::cell(id, producer, "echo input", &vars, &assigned);
    store.save_changes(id, &[unset], &mut writer)?;
    assert_eq!(read(&store, id, "shared")?, None);
    assert_eq!(store.snapshot(id, None)?, snapshot);
    store.save_changes(id, &[assignment(id, producer, 8)?], &mut writer)?;
    assert_eq!(read(&store, id, "shared")?, Some(8));
    Ok(())
}

#[test]
fn generated_temporary_is_distinct_from_a_user_named_temp1() -> Result<()> {
    let dir = tempdir()?;
    let store = NotebookStore::new(dir.path().join("notebooks"));
    let id = store.create("Temporary", User)?.id;
    let producer = cell(&store, id)?;
    let mut vars = ShellVariables::default();
    vars.set("temp1", CliOutput::facet(5_u64))?;
    let temporary = vars.store(CliOutput::facet(7_u64));
    assert_ne!(temporary, "temp1");
    vars.notebook_outputs.record(
        id,
        producer,
        None,
        "echo input",
        NotebookCellResult::Success(CliOutput::facet(9_u64)),
    );
    let change = NotebookDataChange::cell(
        id,
        producer,
        "echo input",
        &vars,
        &["temp1".into(), temporary.clone()],
    );
    store.append_with_values(
        id,
        User,
        NotebookEventKind::SaveResults {
            cells: vec![producer],
            enabled: true,
        },
        &[change],
        &mut NotebookDataCursor::default(),
    )?;
    assert_eq!(read(&store, id, "temp1")?, Some(5));
    assert_eq!(read(&store, id, &temporary)?, None);
    Ok(())
}
