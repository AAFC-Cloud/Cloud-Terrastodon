/// Decoded pixels stay staged when the next frame can admit a page.
/// Use a dedicated texture immediately for ineligible or sparse images.
pub(super) enum CanvasThumbnailUpload {
    Packed,
    Defer,
    Dedicated,
}
