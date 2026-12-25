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
            let noun = if self.waiting == 1 { "image" } else { "images" };
            return Some(format!("{} {noun} still loading", self.waiting));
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

#[test]
fn loading_counts_stay_separate_from_failed_images() {
    use cloud_terrastodon_excalidraw::ExcalidrawElementId;
    let mut images = CanvasVisibleImages {
        waiting: 1,
        ..Default::default()
    };
    assert_eq!(images.progress().as_deref(), Some("Loading image…"));
    images.issues.push(CanvasImageIssue {
        element: ExcalidrawElementId("failed".into()),
        digest: None,
    });
    assert_eq!(images.progress().as_deref(), Some("1 image still loading"));
    images.waiting = 7;
    assert_eq!(images.progress().as_deref(), Some("7 images still loading"));
    images.waiting = 0;
    assert_eq!(images.progress(), None);
}
