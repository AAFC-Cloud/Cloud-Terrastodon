/// A first paint can use a provisional preview. A replacement becomes the
/// primary level. An overview only supplements an already usable primary.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum CanvasTextureTarget {
    FirstPaint,
    Replacement,
    Overview,
}
