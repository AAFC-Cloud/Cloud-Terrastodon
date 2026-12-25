use super::canvas_image_issue::CanvasImageIssue;

/// First-paint feedback for one pane. Count placements, even when several
/// share a texture. Sharpening an existing preview never hides the image.
#[derive(Default)]
pub(super) struct CanvasVisibleImages {
    pub shown: usize,
    pub waiting: usize,
    pub issues: Vec<CanvasImageIssue>,
}

impl CanvasVisibleImages {
    pub fn progress(&self) -> Option<String> {
        if self.waiting == 0 {
            return None;
        }
        if !self.issues.is_empty() {
            // A failure can leave a usable preview. Report it separately
            // instead of promising that every placement will appear.
            return Some(format!("{} still loading", self.waiting));
        }
        if self.shown == 0 && self.waiting == 1 {
            return Some("Loading image…".to_owned());
        }
        Some(format!(
            "{} of {} images shown",
            self.shown,
            self.shown + self.waiting
        ))
    }
}
