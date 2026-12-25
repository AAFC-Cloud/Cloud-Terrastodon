use super::CanvasRaster;

/// Pixels ready for a texture and whether producing them required decoding an
/// original asset. A disk preview read never counts as a source decode.
pub struct CanvasImageLevel {
    pub pixels: CanvasRaster,
    /// A larger request should refine this level if it was only a preview.
    pub side: u32,
    pub decoded_source: bool,
}
