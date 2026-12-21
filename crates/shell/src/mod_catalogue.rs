use crate::AgentShellCommand;
use cloud_terrastodon_ctmp::Command;
use cloud_terrastodon_ctmp::Manifest;
use cloud_terrastodon_ctmp::ModDescriptor;
use cloud_terrastodon_ctmp::PROTOCOL;
use cloud_terrastodon_ctmp::file_digest;
use cloud_terrastodon_mods::Build;
use cloud_terrastodon_mods::Origin;
use cloud_terrastodon_mods::Snapshot;
use cloud_terrastodon_mods::Store;
use eyre::Result;
use eyre::eyre;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::LazyLock;
use std::sync::OnceLock;

static HOST: OnceLock<()> = OnceLock::new();

pub fn host_catalogue_enabled() -> bool {
    HOST.get().is_some()
}

/// Enable the CT application profile at host startup. Standalone embedded
/// shells retain their explicitly linked commands without touching user data.
pub fn use_host_catalogue() {
    HOST.get_or_init(|| ());
}

tokio::task_local! { static DISPLAY: Option<std::sync::Arc<Snapshot>>; }
/// Scope synchronous GUI parsing and help to a previously loaded inventory.
/// Spawned execution tasks still perform fresh admission checks.
pub fn with_display_catalogue<T>(
    snapshot: Option<std::sync::Arc<Snapshot>>,
    draw: impl FnOnce() -> T,
) -> T {
    DISPLAY.sync_scope(snapshot, draw)
}
pub(crate) fn live_catalogue() -> Result<Option<std::sync::Arc<Snapshot>>> {
    if let Ok(snapshot) = DISPLAY.try_with(Clone::clone) {
        return Ok(snapshot);
    }

    HOST.get()
        .map(|()| mod_store()?.snapshot().map(std::sync::Arc::new))
        .transpose()
}

pub fn mod_store() -> Result<&'static Store> {
    static STORE: LazyLock<Result<Store>> = LazyLock::new(|| {
        let mut roots: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let operations = AgentShellCommand::catalogue().map_err(|e| eyre!("{e:#}"))?;
        for operation in operations {
            let owner = operation.mod_id();
            let names = roots.entry(owner).or_default();
            for spelling in std::iter::once(&operation.name).chain(&operation.aliases) {
                if let Some(root) = spelling.split_whitespace().next() {
                    if owner == "azure-dev-ops" && matches!(root, "az" | "azure") {
                        // A shared native parent is already reserved by Azure.
                        continue;
                    }
                    names.insert(root);
                }
            }
        }
        let mods = roots
            .into_iter()
            .map(|(id, names)| ModDescriptor {
                id: id.to_owned(),
                commands: names
                    .into_iter()
                    .map(|name| Command::new(name, &[]))
                    .collect(),
                things: BTreeMap::new(),
            })
            .collect();
        let store = Store::new(
            Store::profile(),
            Build {
                digest: file_digest(&std::env::current_exe()?)?,
                origin: Origin::BuiltIn,
                manifest: Manifest {
                    protocol: PROTOCOL,
                    provider: "cloud-terrastodon".into(),
                    version: env!("CARGO_PKG_VERSION").into(),
                    mods,
                    dependencies: BTreeMap::new(),
                },
            },
        )?;
        Ok(store
            .with_builtin_commands(move |owner, root| builtin_commands(operations, owner, root)))
    });
    STORE.as_ref().map_err(|error| eyre!("{error:#}"))
}

fn builtin_commands(operations: &[AgentShellCommand], owner: &str, root: &str) -> Vec<String> {
    operations
        .iter()
        .filter(|operation| operation.mod_id() == owner)
        .filter_map(|operation| {
            let spelling = std::iter::once(&operation.name)
                .chain(&operation.aliases)
                .find(|path| path.split_whitespace().next() == Some(root))?;
            let name = &operation.name;
            let path = if spelling == name {
                name.clone()
            } else {
                format!("{spelling} (alias of {name})")
            };
            Some(format!("{path} — {}", operation.canonical_operation_name()))
        })
        .collect()
}

#[test]
fn conflicting_alias_identifies_the_linked_command_and_its_rust_namespace() -> Result<()> {
    let command = AgentShellCommand::resolve("select")?;
    let details = builtin_commands(std::slice::from_ref(command), "shell", "get");
    assert_eq!(details.len(), 1);
    assert!(details[0].contains("get (alias of select)"), "{details:?}");
    assert!(
        details[0].contains("cloud_terrastodon_shell::select_command::SelectCommand"),
        "{details:?}"
    );
    assert!(builtin_commands(std::slice::from_ref(command), "other", "get").is_empty());
    Ok(())
}
