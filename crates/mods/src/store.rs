use crate::AddProgress;
use crate::Build;
use crate::Catalogue;
use crate::Change;
use crate::Origin;
use crate::Snapshot;
use crate::cached_snapshot::CachedSnapshot;
use crate::cached_snapshot::VerifiedFiles;
use cloud_terrastodon_pathing::AppDir;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::time::SystemTime;
use tempfile::NamedTempFile;
use tokio::sync::watch;

type BuiltinCommands = dyn Fn(&str, &str) -> Vec<String> + Send + Sync;
type VerifiedMod = (
    cloud_terrastodon_ctmp::Manifest,
    VerifiedFiles,
    std::result::Result<(), String>,
);
type VerifiedMods = BTreeMap<String, VerifiedMod>;

/// A single profile. The stable lock file survives atomic catalogue replacement.
pub struct Store {
    directory: PathBuf,
    host: Build,
    builtin_commands: Box<BuiltinCommands>,
    // Discovery observations keyed by file metadata stamps so unchanged stale
    // builds do not rehash large runtime bundles on every snapshot. Admission
    // and permission edits still call `Build::verify` directly.
    verified: Mutex<VerifiedMods>,
    cached_snapshot: Mutex<Option<CachedSnapshot>>,
}

static GENERATION: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::channel(0).0);
impl Store {
    /// Process-local invalidation for catalogue views, including shell mutations.
    pub fn generation() -> u64 {
        *GENERATION.borrow()
    }
    /// Wake managed providers immediately after a local catalogue commit.
    pub fn subscribe_generation() -> watch::Receiver<u64> {
        GENERATION.subscribe()
    }

    pub fn profile() -> PathBuf {
        std::env::var_os("CTMP_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| AppDir::Config.as_path_buf().join("mods"))
    }

    pub fn new(directory: PathBuf, host: Build) -> Result<Self> {
        ensure!(
            matches!(host.origin, Origin::BuiltIn),
            "host contract required"
        );
        host.manifest.validate()?;
        Ok(Self {
            directory,
            host,
            builtin_commands: Box::new(|_, _| Vec::new()),
            verified: Mutex::default(),
            cached_snapshot: Mutex::default(),
        })
    }

    /// Look up linked command paths only when a root conflicts. The on-disk
    /// host manifest reserves roots and does not carry the linked Rust schema.
    pub fn with_builtin_commands(
        mut self,
        lookup: impl Fn(&str, &str) -> Vec<String> + Send + Sync + 'static,
    ) -> Self {
        self.builtin_commands = Box::new(lookup);
        self
    }

    // Writers publish by atomic replacement. Discovery can read one complete
    // generation without locking, then merge into the latest one under lock.
    fn read_catalogue(&self) -> Result<Catalogue> {
        match fs::read_to_string(self.directory.join("catalogue.json")) {
            Ok(contents) => facet_json::from_str(&contents).wrap_err("invalid mod catalogue"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Catalogue::default()),
            Err(error) => Err(error.into()),
        }
    }

    fn transaction(&self, edit: impl FnOnce(&mut Catalogue) -> Result<()>) -> Result<Snapshot> {
        Ok((*self.transaction_arc(edit)?).clone())
    }

    fn transaction_arc(
        &self,
        edit: impl FnOnce(&mut Catalogue) -> Result<()>,
    ) -> Result<Arc<Snapshot>> {
        fs::create_dir_all(&self.directory)?;
        let lock = fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.directory.join("catalogue.lock"))?;
        lock.lock()?;
        let path = self.directory.join("catalogue.json");
        let existing_bytes = match fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        let mut catalogue = match existing_bytes.as_deref() {
            Some(bytes) => facet_json::from_slice(bytes).wrap_err("invalid mod catalogue")?,
            None => Catalogue::default(),
        };
        let before = catalogue.clone();
        catalogue.prune_unregistered();
        catalogue.remember(self.host.clone());
        edit(&mut catalogue)?;
        self.verified
            .lock()
            .map_err(|error| eyre!("inventory cache unavailable: {error}"))?
            .retain(|key, _| catalogue.builds.contains_key(key));
        let changed = catalogue != before;
        let snapshot = self.observe(catalogue)?;
        let catalogue_bytes = if changed {
            let encoded = facet_json::to_string(&snapshot.catalogue)?.into_bytes();
            let mut file = NamedTempFile::new_in(&self.directory)?;
            file.write_all(&encoded)?;
            file.as_file().sync_all()?;
            file.persist(path).map_err(|e| e.error)?;
            GENERATION.send_modify(|generation| *generation += 1);
            Some(encoded)
        } else {
            existing_bytes
        };
        let snapshot = Arc::new(snapshot);
        if let Some(catalogue_bytes) = catalogue_bytes {
            let external_stamps = Self::external_stamps(&snapshot.catalogue);
            let mut cache = self
                .cached_snapshot
                .lock()
                .map_err(|error| eyre!("snapshot cache unavailable: {error}"))?;
            *cache = Some(CachedSnapshot {
                generation: Self::generation(),
                catalogue_bytes,
                external_stamps,
                snapshot: Arc::clone(&snapshot),
            });
        }
        Ok(snapshot)
    }

    fn external_stamps(catalogue: &Catalogue) -> Vec<(String, Option<VerifiedFiles>)> {
        catalogue
            .builds
            .values()
            .filter(|build| build.origin.executable().is_some())
            .map(|build| (build.digest.clone(), Self::stamps(build).ok().flatten()))
            .collect()
    }

    fn stamps(build: &Build) -> Result<Option<VerifiedFiles>> {
        let Some(path) = build.origin.executable() else {
            return Ok(None);
        };
        let parent = path
            .parent()
            .ok_or_else(|| eyre!("missing provider directory"))?;
        let mut stamps = Vec::new();
        for file in std::iter::once(path.to_owned()).chain(
            build
                .manifest
                .dependencies
                .keys()
                .map(|name| parent.join(name)),
        ) {
            let metadata = file
                .metadata()
                .wrap_err_with(|| format!("checking {}", file.display()))?;
            stamps.push((file, metadata.len(), metadata.modified()?));
        }

        Ok(Some(stamps))
    }

    fn observe(&self, catalogue: Catalogue) -> Result<Snapshot> {
        Snapshot::observe(catalogue, self.builtin_commands.as_ref(), |build| {
            let Some(stamps) = Self::stamps(build)? else {
                return build.verify(&self.host.digest);
            };
            let mut cache = self
                .verified
                .lock()
                .map_err(|error| eyre!("inventory cache unavailable: {error}"))?;
            if let Some((manifest, files, outcome)) = cache.get(&build.digest)
                && manifest == &build.manifest
                && files == &stamps
            {
                return match outcome {
                    Ok(()) => Ok(()),
                    Err(message) => Err(eyre!("{message}")),
                };
            }
            let outcome = build
                .verify(&self.host.digest)
                .map_err(|error| format!("{error:#}"));
            cache.insert(
                build.digest.clone(),
                (build.manifest.clone(), stamps, outcome.clone()),
            );
            match outcome {
                Ok(()) => Ok(()),
                Err(message) => Err(eyre!("{message}")),
            }
        })
    }

    /// Detect catalogue replacement while a provider is waiting for authorization
    /// or a response, without reacquiring the transaction lock.
    pub fn catalogue_stamp(&self) -> Result<(u64, SystemTime, Option<SystemTime>)> {
        let file = self.directory.join("catalogue.json").metadata()?;
        Ok((file.len(), file.modified()?, file.created().ok()))
    }

    /// Return a shared snapshot, reusing the last observed snapshot when
    /// `catalogue.json` and every registered external build's file stamps are
    /// unchanged.
    pub fn snapshot_arc(&self) -> Result<Arc<Snapshot>> {
        if let Ok(catalogue_bytes) = fs::read(self.directory.join("catalogue.json")) {
            let generation = Self::generation();
            let cache = self
                .cached_snapshot
                .lock()
                .map_err(|error| eyre!("snapshot cache unavailable: {error}"))?;
            if let Some(cached) = cache.as_ref()
                && cached.generation == generation
                && cached.catalogue_bytes == catalogue_bytes
            {
                let stamps_match = cached.external_stamps.iter().all(|(digest, expected)| {
                    cached
                        .snapshot
                        .catalogue
                        .builds
                        .get(digest)
                        .is_some_and(|build| Self::stamps(build).ok().flatten() == *expected)
                });
                if stamps_match {
                    return Ok(Arc::clone(&cached.snapshot));
                }
            }
        }
        self.transaction_arc(|_| Ok(()))
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        self.snapshot_arc().map(|snapshot| (*snapshot).clone())
    }

    /// Inspect before displaying an authorization prompt. The same digest
    /// must still be present when adding the reviewed executable.
    pub fn add(&self, path: &Path, in_place: bool, expected: Option<&str>) -> Result<Snapshot> {
        self.add_with_progress(path, in_place, expected, |_| {})
    }

    pub fn add_with_progress(
        &self,
        path: &Path,
        in_place: bool,
        expected: Option<&str>,
        mut report: impl FnMut(&AddProgress),
    ) -> Result<Snapshot> {
        let mut build = Build::inspect_with_progress(path, "Checking source files", &mut report)?;
        ensure!(
            expected.is_none_or(|id| id == build.digest),
            "candidate changed since review"
        );
        let source = path.canonicalize()?;
        let mut verified = None;
        if !in_place {
            (build.origin, verified) = self.stage(&source, &build, &mut report)?;
        }
        report(&AddProgress::new("Waiting for catalogue"));
        self.transaction(|catalogue| {
            let stamps = Self::stamps(&build)?.ok_or_else(|| eyre!("missing installed files"))?;
            // Reuse only our own successfully published temporary bundle.
            // An existing directory or a competing publisher needs fresh verification.
            if verified.as_ref() != Some(&stamps) {
                build.verify_with_progress(&self.host.digest, &mut report)?;
            }
            self.verified
                .lock()
                .map_err(|error| eyre!("inventory cache unavailable: {error}"))?
                .insert(
                    build.digest.clone(),
                    (build.manifest.clone(), stamps, Ok(())),
                );
            report(&AddProgress::new("Updating catalogue"));
            catalogue.remember(build);
            Ok(())
        })
    }

    fn stage(
        &self,
        source: &Path,
        build: &Build,
        report: &mut dyn FnMut(&AddProgress),
    ) -> Result<(Origin, Option<VerifiedFiles>)> {
        let mut verified = None;
        let versions = self.directory.join("versions");
        fs::create_dir_all(&versions)?;
        let directory = versions.join(&build.digest);
        let name = source
            .file_name()
            .ok_or_else(|| eyre!("no executable name"))?;
        let parent = source
            .parent()
            .ok_or_else(|| eyre!("no executable directory"))?;
        let executable = directory.join(name);
        if !directory.exists() {
            let temp = tempfile::tempdir_in(&versions)?;
            use std::io::Read;
            let files = std::iter::once(name)
                .chain(build.manifest.dependencies.keys().map(std::ffi::OsStr::new));
            let mut progress = AddProgress::new("Copying files");
            for file in files.clone() {
                progress.include(&parent.join(file))?;
            }
            let mut buffer = vec![0; 1024 * 1024];
            for file in files {
                let mut input = fs::File::open(parent.join(file))?;
                let mut output = fs::File::create_new(temp.path().join(file))?;
                let label = file.to_string_lossy();
                progress.update(&label, 0, false);
                report(&progress);
                loop {
                    let size = input.read(&mut buffer)?;
                    if size == 0 {
                        break;
                    }
                    output.write_all(&buffer[..size])?;
                    progress.update(&label, size as u64, false);
                    report(&progress);
                }
                output.flush()?;
                progress.update(&label, 0, true);
                report(&progress);
            }
            let mut candidate = build.clone();
            candidate.origin = Origin::InPlace(temp.path().join(name));
            let stamps = Self::stamps(&candidate)?.ok_or_else(|| eyre!("missing staged files"))?;
            let staged = Build::inspect_with_progress(
                &temp.path().join(name),
                "Verifying staged files",
                report,
            )?;
            ensure!(
                staged.digest == build.digest,
                "candidate changed during staging"
            );
            match fs::rename(temp.path(), &directory) {
                Ok(()) => {
                    let mut installed = Vec::new();
                    for (file, len, modified) in stamps {
                        installed.push((
                            directory.join(file.strip_prefix(temp.path())?),
                            len,
                            modified,
                        ));
                    }
                    verified = Some(installed);
                }
                Err(error) if !directory.exists() => return Err(error.into()),
                Err(_) => {}
            }
        }
        Ok((
            Origin::Managed {
                source: source.to_owned(),
                executable,
            },
            verified,
        ))
    }

    /// Recheck known sources and same-name candidates on PATH without launching
    /// them. Only new builds become pending. Keep an existing managed copy.
    pub fn discover(&self) -> Result<Snapshot> {
        let search = std::env::var_os("PATH").unwrap_or_default();
        self.discover_in(std::env::split_paths(&search).collect())
    }

    pub fn discover_in(&self, search: Vec<PathBuf>) -> Result<Snapshot> {
        let mut catalogue = self.read_catalogue()?;
        catalogue.prune_unregistered();
        let mut sources = BTreeSet::new();
        for build in catalogue.builds.values() {
            let source = match &build.origin {
                Origin::BuiltIn => continue,
                Origin::InPlace(path) | Origin::Managed { source: path, .. } => path,
            };
            sources.insert(source.clone());
            if let Some(name) = source.file_name() {
                sources.extend(
                    search
                        .iter()
                        .filter(|p| p.is_absolute())
                        .map(|dir| dir.join(name)),
                );
            }
        }
        let mut inspected = Vec::new();
        for source in sources {
            match Build::inspect(&source) {
                Ok(build) => match Self::stamps(&build) {
                    Ok(Some(stamps)) => inspected.push((build, stamps)),
                    Ok(None) => {
                        tracing::warn!(path = %source.display(), "Missing candidate executable")
                    }
                    Err(error) => {
                        tracing::warn!(path = %source.display(), %error, "Candidate changed during inspection")
                    }
                },
                Err(error) => {
                    tracing::warn!(path = %source.display(), %error, "Skipping invalid mod candidate")
                }
            }
        }
        self.transaction(|catalogue| {
            let mut cache = self
                .verified
                .lock()
                .map_err(|error| eyre!("inventory cache unavailable: {error}"))?;
            for (build, stamps) in inspected {
                if !catalogue.builds.contains_key(&build.digest) {
                    cache.insert(
                        build.digest.clone(),
                        (build.manifest.clone(), stamps, Ok(())),
                    );
                    catalogue.remember(build);
                }
            }
            Ok(())
        })
    }

    #[tracing::instrument(name = "change_mods", skip_all, fields(edits = changes.len()))]
    pub fn change(&self, changes: &[Change]) -> Result<Snapshot> {
        self.transaction(|catalogue| {
            let current = self.observe(catalogue.clone())?;
            catalogue.apply(changes, &self.host.digest)?;
            let proposed = self.observe(catalogue.clone())?;
            let mut verified = BTreeSet::new();
            for edit in changes {
                match edit {
                    Change::Permit(key) | Change::Activate(key) => {
                        let row = proposed.row(key)?;
                        ensure!(row.present, "cannot permit {key}: {:?}", row.issue);
                        let (build, _) = proposed.catalogue.resolve(key)?;
                        if verified.insert(&build.digest) {
                            build.verify(&self.host.digest)?;
                        }
                        if matches!(edit, Change::Activate(_)) {
                            proposed.require_active(key)?;
                        }
                    }
                    _ => {}
                }
            }
            for row in current.rows.iter().filter(|row| row.active) {
                if catalogue.selections.get(&row.id) == Some(&row.key) {
                    proposed.require_active(&row.key)?;
                }
            }
            Ok(())
        })
    }

    /// Forget unselected registrations whose files are absent or incompatible with
    /// this build, without deleting files on disk or discarding selected updates.
    #[tracing::instrument(name = "prune_mods", skip_all)]
    pub fn prune(&self) -> Result<Snapshot> {
        self.transaction(|catalogue| {
            let current = self.observe(catalogue.clone())?;
            let edits = current.prune_changes();
            if !edits.is_empty() {
                catalogue.apply(&edits, &self.host.digest)?;
            }
            Ok(())
        })
    }
}
