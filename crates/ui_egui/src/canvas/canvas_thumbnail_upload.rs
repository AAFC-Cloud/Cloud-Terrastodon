/// Decoded pixels stay staged when the next frame can admit a page.
/// Use a dedicated texture immediately for ineligible or sparse images.
pub(super) enum CanvasThumbnailUpload {
    /// Bytes added to this frame, zero for a tile in a pending page.
    Packed(usize),
    Defer,
    Dedicated,
}
