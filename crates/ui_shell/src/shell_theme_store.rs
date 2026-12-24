use crate::inheritance::Inheritance;
use crate::portal_window_id::PortalWindowId;
use crate::shell_appearance_preferences::ShellAppearancePreferences;
use crate::shell_theme_id::ShellThemeId;
use crate::shell_theme_resource::ShellThemeResource;
use crate::shell_theme_selection::ShellThemeSelection;
use eframe::egui::Context;
use eframe::egui::Id;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

/// Cached view of built-in presets, custom `*.theme.json` files, and the shared
/// global active selection stored under `%LOCALAPPDATA%\Teamy\themes` (Windows)
/// or `$XDG_CONFIG_HOME/teamy/themes` (Unix).
///
/// Loaded once into `egui::Context` temp memory and refreshed only on explicit
/// user mutations or reload so frame rendering never performs disk I/O.
#[derive(Clone, Debug)]
pub struct ShellThemeStore {
    pub directory: PathBuf,
    pub global_selection: ShellThemeSelection,
    pub themes: BTreeMap<ShellThemeId, ShellThemeResource>,
    pub load_warnings: Vec<String>,
}

impl ShellThemeStore {
    const SELECTION_FILE: &'static str = "selection.json";
    const THEME_SUFFIX: &'static str = ".theme.json";

    #[must_use]
    pub fn cache_id() -> Id {
        Id::new("shell-theme-store-cache-v1")
    }

    /// Resolve the shared Teamy themes directory across all desktop shell apps.
    #[must_use]
    pub fn default_directory() -> PathBuf {
        if let Some(explicit) = env::var_os("TEAMY_THEMES_DIR")
            && !explicit.is_empty()
        {
            return PathBuf::from(explicit);
        }
        #[cfg(windows)]
        if let Some(local_app_data) = env::var_os("LOCALAPPDATA")
            && !local_app_data.is_empty()
        {
            return PathBuf::from(local_app_data).join("Teamy").join("themes");
        }
        #[cfg(target_os = "macos")]
        if let Some(home) = env::var_os("HOME")
            && !home.is_empty()
        {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Teamy")
                .join("themes");
        }
        if let Some(xdg) = env::var_os("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            return PathBuf::from(xdg).join("teamy").join("themes");
        }
        if let Some(home) = env::var_os("HOME")
            && !home.is_empty()
        {
            return PathBuf::from(home)
                .join(".config")
                .join("teamy")
                .join("themes");
        }
        PathBuf::from("teamy-themes")
    }

    /// Load built-in presets, custom themes, and `selection.json` from `directory`.
    #[must_use]
    pub fn load_from(directory: PathBuf) -> Self {
        let mut themes = BTreeMap::new();
        for preset in ShellThemeResource::built_in_presets() {
            themes.insert(preset.id.clone(), preset);
        }
        let mut load_warnings = Vec::new();
        let selection_path = directory.join(Self::SELECTION_FILE);
        let global_selection = match fs::read_to_string(&selection_path) {
            Ok(raw) => match facet_json::from_str::<ShellThemeSelection>(&raw) {
                Ok(selection) => selection,
                Err(error) => {
                    load_warnings.push(format!(
                        "Could not parse {}: {error}",
                        selection_path.display()
                    ));
                    ShellThemeSelection::default()
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                ShellThemeSelection::default()
            }
            Err(error) => {
                load_warnings.push(format!(
                    "Could not read {}: {error}",
                    selection_path.display()
                ));
                ShellThemeSelection::default()
            }
        };

        if let Ok(entries) = fs::read_dir(&directory) {
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if !name.ends_with(Self::THEME_SUFFIX) {
                    continue;
                }
                match fs::read_to_string(&path) {
                    Ok(raw) => match facet_json::from_str::<ShellThemeResource>(&raw) {
                        Ok(mut resource) => {
                            if resource.id.is_built_in() {
                                load_warnings.push(format!(
                                    "Ignored {} because '{}' is a reserved built-in theme id",
                                    path.display(),
                                    resource.id
                                ));
                                continue;
                            }
                            resource.built_in = false;
                            themes.insert(resource.id.clone(), resource);
                        }
                        Err(error) => {
                            load_warnings
                                .push(format!("Could not parse theme {}: {error}", path.display()));
                        }
                    },
                    Err(error) => {
                        load_warnings
                            .push(format!("Could not read theme {}: {error}", path.display()));
                    }
                }
            }
        }

        Self {
            directory,
            global_selection,
            themes,
            load_warnings,
        }
    }

    /// Return the cached theme store for `ctx`, loading from disk once if not yet cached.
    #[must_use]
    pub fn cached(ctx: &Context) -> Self {
        if let Some(existing) = ctx.data(|data| data.get_temp::<Self>(Self::cache_id())) {
            return existing;
        }
        let loaded = Self::load_from(Self::default_directory());
        ctx.data_mut(|data| data.insert_temp(Self::cache_id(), loaded.clone()));
        loaded
    }

    /// Reload themes and shared selection from disk into `ctx`'s memory cache.
    pub fn reload(ctx: &Context) -> Self {
        let dir = ctx
            .data(|data| data.get_temp::<Self>(Self::cache_id()))
            .map_or_else(Self::default_directory, |store| store.directory);
        let reloaded = Self::load_from(dir);
        ctx.data_mut(|data| data.insert_temp(Self::cache_id(), reloaded.clone()));
        ctx.request_repaint();
        reloaded
    }

    /// Replace the cached store in `ctx` (useful after writes or in headless tests).
    pub fn store_in_cache(ctx: &Context, store: Self) {
        ctx.data_mut(|data| data.insert_temp(Self::cache_id(), store));
        ctx.request_repaint();
    }

    #[must_use]
    pub fn all_themes(&self) -> Vec<&ShellThemeResource> {
        let mut built_in: Vec<&ShellThemeResource> =
            self.themes.values().filter(|t| t.built_in).collect();
        let mut custom: Vec<&ShellThemeResource> =
            self.themes.values().filter(|t| !t.built_in).collect();
        built_in.sort_by(|a, b| a.name.cmp(&b.name));
        custom.sort_by(|a, b| a.name.cmp(&b.name));
        built_in.extend(custom);
        built_in
    }

    #[must_use]
    pub fn get(&self, id: &ShellThemeId) -> Option<&ShellThemeResource> {
        self.themes.get(id)
    }

    /// Generate a unique custom slug based on `desired_name` that does not collide with
    /// built-in or existing custom themes.
    #[must_use]
    pub fn unique_custom_id(&self, desired_name: &str) -> ShellThemeId {
        let base = ShellThemeId::slugify(desired_name);
        if !base.is_built_in() && !self.themes.contains_key(&base) {
            return base;
        }
        for suffix in 2_u32..10_000 {
            let candidate_str = format!("{}-{}", base.as_str(), suffix);
            if let Ok(candidate) = ShellThemeId::try_from(candidate_str)
                && !candidate.is_built_in()
                && !self.themes.contains_key(&candidate)
            {
                return candidate;
            }
        }
        ShellThemeId::slugify("custom-theme-copy")
    }

    /// Resolve effective selection across `Shared Global -> Per-App -> Per-Window`.
    #[must_use]
    pub fn effective_selection(
        &self,
        appearance: &ShellAppearancePreferences,
        window: PortalWindowId,
    ) -> ShellThemeSelection {
        match appearance.effective_window_theme_override(window) {
            Inheritance::Override(selection) => selection,
            Inheritance::Inherit => match appearance.effective_app_theme_override() {
                Inheritance::Override(selection) => selection,
                Inheritance::Inherit => self.global_selection.clone(),
            },
        }
    }

    /// Resolve the concrete [`ShellThemeResource`] for `window` given OS dark polarity.
    #[must_use]
    pub fn resolve_theme(
        &self,
        appearance: &ShellAppearancePreferences,
        window: PortalWindowId,
        system_dark: bool,
    ) -> ShellThemeResource {
        let selection = self.effective_selection(appearance, window);
        let target_id = selection.resolve_id(system_dark);
        if let Some(found) = self.themes.get(target_id) {
            return found.clone();
        }
        if system_dark {
            ShellThemeResource::azure_dark()
        } else {
            ShellThemeResource::azure_light()
        }
    }

    /// Persist a custom theme atomically to `<directory>/<id>.theme.json`.
    pub fn save_custom_theme(&mut self, mut theme: ShellThemeResource) -> Result<PathBuf> {
        ensure!(
            !theme.id.is_built_in(),
            "Built-in theme '{}' cannot be overwritten; fork it to a custom theme first",
            theme.id
        );
        theme.built_in = false;
        theme.schema_version = ShellThemeResource::SCHEMA_VERSION;
        let path = self.theme_path(&theme.id);
        let encoded = facet_json::to_string_pretty(&theme)?;
        write_atomic(&path, &encoded)?;
        self.themes.insert(theme.id.clone(), theme);
        Ok(path)
    }

    /// Delete a custom theme file from disk and remove it from the in-memory catalog.
    pub fn delete_custom_theme(&mut self, id: &ShellThemeId) -> Result<()> {
        ensure!(
            !id.is_built_in(),
            "Built-in theme '{}' cannot be deleted",
            id
        );
        let path = self.theme_path(id);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error)
                    .wrap_err_with(|| format!("Could not remove theme file {}", path.display()));
            }
        }
        self.themes.remove(id);
        Ok(())
    }

    /// Persist the shared global theme selection to `<directory>/selection.json`.
    pub fn save_global_selection(&mut self, selection: ShellThemeSelection) -> Result<PathBuf> {
        let path = self.directory.join(Self::SELECTION_FILE);
        let encoded = facet_json::to_string_pretty(&selection)?;
        write_atomic(&path, &encoded)?;
        self.global_selection = selection;
        Ok(path)
    }

    #[must_use]
    pub fn theme_path(&self, id: &ShellThemeId) -> PathBuf {
        self.directory
            .join(format!("{}{}", id.as_str(), Self::THEME_SUFFIX))
    }
}

fn write_atomic(path: &Path, contents: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .wrap_err_with(|| format!("Could not create themes directory {}", parent.display()))?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, contents)
        .wrap_err_with(|| format!("Could not write temporary file {}", tmp.display()))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path).wrap_err_with(|| format!("Could not persist {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell_theme_choice::ShellThemeChoice;
    use tempfile::TempDir;

    #[test]
    fn persists_custom_themes_global_selection_and_cascades_overrides() -> Result<()> {
        let dir = TempDir::new()?;
        let mut store = ShellThemeStore::load_from(dir.path().to_path_buf());
        assert_eq!(store.all_themes().len(), 4);

        let custom_id = store.unique_custom_id("Midnight Ocean");
        let custom =
            ShellThemeResource::teamy_slate().fork(custom_id.clone(), "Midnight Ocean".to_owned());
        store.save_custom_theme(custom.clone())?;

        let global = ShellThemeSelection {
            choice: ShellThemeChoice::Auto,
            preferred_light: ShellThemeId::azure_light(),
            preferred_dark: custom_id.clone(),
        };
        store.save_global_selection(global.clone())?;

        // Reload from disk to verify persistence.
        let reloaded = ShellThemeStore::load_from(dir.path().to_path_buf());
        assert!(
            reloaded.load_warnings.is_empty(),
            "{:?}",
            reloaded.load_warnings
        );
        assert_eq!(reloaded.global_selection, global);
        assert_eq!(reloaded.get(&custom_id), Some(&custom));

        // Verify cascade: Global Auto -> Per-App override -> Per-Window override.
        let mut appearance = ShellAppearancePreferences::default();
        assert_eq!(
            reloaded
                .resolve_theme(&appearance, PortalWindowId::ROOT, true)
                .id,
            custom_id
        );
        assert_eq!(
            reloaded
                .resolve_theme(&appearance, PortalWindowId::ROOT, false)
                .id,
            ShellThemeId::azure_light()
        );

        appearance.app_theme =
            Inheritance::Override(ShellThemeSelection::pinned(ShellThemeId::teamy_slate()));
        assert_eq!(
            reloaded
                .resolve_theme(&appearance, PortalWindowId::ROOT, false)
                .id,
            ShellThemeId::teamy_slate()
        );

        appearance.window_theme_selections.insert(
            2,
            Inheritance::Override(ShellThemeSelection::pinned(
                ShellThemeId::high_contrast_dark(),
            )),
        );
        assert_eq!(
            reloaded
                .resolve_theme(&appearance, PortalWindowId(2), false)
                .id,
            ShellThemeId::high_contrast_dark()
        );

        // Built-in themes cannot be overwritten or deleted.
        let mut mutable = reloaded;
        assert!(
            mutable
                .delete_custom_theme(&ShellThemeId::azure_dark())
                .is_err()
        );
        mutable.delete_custom_theme(&custom_id)?;
        assert!(mutable.get(&custom_id).is_none());
        Ok(())
    }
}
