use crate::BackgroundWindowSize;
use crate::canvas::CanvasAddress;
use crate::gui_work_cache::GuiWorkCache;
use cloud_terrastodon_cache::WorkCacheActivity;
use std::sync::Arc;

/// Desktop launch settings supplied by the CLI or an embedding application.
#[derive(Default)]
pub struct GuiLaunch {
    pub cache_activity: Option<WorkCacheActivity>,
    pub background_size: Option<BackgroundWindowSize>,
    /// Render the editor's current request using the host's CLI schema.
    pub canvas_command: Option<fn(CanvasAddress) -> eyre::Result<String>>,
}

impl GuiLaunch {
    pub(crate) fn work_cache(self) -> GuiWorkCache {
        match self.cache_activity {
            Some(activity) => GuiWorkCache::ActivityScoped(Arc::new(activity)),
            None => GuiWorkCache::CallerOwned,
        }
    }
}
