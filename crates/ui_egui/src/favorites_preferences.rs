use crate::app::MyApp;
use cloud_terrastodon_shell::FavoriteFolderId;
use eframe::Storage;
use facet::Facet;

/// Stored in eframe preferences per workspace, separately from the portable tree.
#[derive(Clone, Debug, Facet)]
pub(crate) struct FavoritesPreferences {
    pub bar_visible: bool,
    pub recent: Vec<FavoriteFolderId>,
    pub show_tab_groups: bool,
}

impl Default for FavoritesPreferences {
    fn default() -> Self {
        Self {
            bar_visible: true,
            recent: Vec::new(),
            show_tab_groups: false,
        }
    }
}

impl FavoritesPreferences {
    pub fn remember(&mut self, folder: FavoriteFolderId) {
        self.recent.retain(|id| *id != folder);
        self.recent.insert(0, folder);
        self.recent.truncate(6);
    }
}

impl MyApp {
    fn favorites_preferences_key(&self) -> String {
        self.executor.account_scope().map_or_else(
            || "regular".to_owned(),
            |scope| format!("demo-{}", scope.account_id()),
        )
    }

    pub(crate) fn restore_favorites_preferences(&mut self, storage: Option<&dyn Storage>) {
        if let Some(bytes) = storage.and_then(|s| s.get_string("cloud_terrastodon.favorites.v1")) {
            match facet_json::from_str(&bytes) {
                Ok(preferences) => self.favorites_preferences = preferences,
                Err(_) => {
                    self.favorites.error =
                        Some("Could not load favorites bar preferences".to_owned())
                }
            }
        }
        self.load_favorites_preferences();
    }
    pub(crate) fn load_favorites_preferences(&mut self) {
        self.favorites.preferences = self
            .favorites_preferences
            .get(&self.favorites_preferences_key())
            .cloned()
            .unwrap_or_default();
    }
    pub(crate) fn remember_favorites_preferences(&mut self) {
        self.favorites_preferences.insert(
            self.favorites_preferences_key(),
            self.favorites.preferences.clone(),
        );
    }
    pub(crate) fn save_favorites_preferences(&mut self, storage: &mut dyn Storage) {
        self.remember_favorites_preferences();
        match facet_json::to_string(&self.favorites_preferences) {
            Ok(preferences) => storage.set_string("cloud_terrastodon.favorites.v1", preferences),
            Err(_) => tracing::warn!("Could not save favorites bar preferences"),
        }
    }
}
