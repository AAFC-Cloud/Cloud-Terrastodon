use eframe::egui::ViewportId;

/// Stable identifier for one Cloud Terrastodon OS window (`ROOT` or a torn-off secondary window).
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct PortalWindowId(pub u64);

impl PortalWindowId {
    pub const ROOT: Self = Self(0);

    pub const fn is_root(self) -> bool {
        self.0 == 0
    }

    pub fn viewport_id(self) -> ViewportId {
        if self.is_root() {
            ViewportId::ROOT
        } else {
            ViewportId::from_hash_of(("cloud-terrastodon-portal-window", self.0))
        }
    }

    pub fn label(self) -> String {
        if self.is_root() {
            "Main window".to_owned()
        } else {
            format!("Window {}", self.0 + 1)
        }
    }
}
