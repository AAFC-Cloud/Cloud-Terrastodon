use facet::Facet;
/// Canvas choices correspond to the [Excalidraw font IDs](https://github.com/excalidraw/excalidraw/blob/master/packages/common/src/constants.ts).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Facet)]
#[repr(u8)]
pub enum CanvasTypeface {
    Sketch = 1,
    #[default]
    Sans = 2,
    Mono = 3,
    Excalifont = 5,
}

impl CanvasTypeface {
    pub const EXCALIFONT_BYTES: &'static [u8] =
        include_bytes!("../../fonts/Excalifont-Regular.ttf");
    pub const SKETCH_BYTES: &'static [u8] = include_bytes!("../../fonts/TerrastodonSketch.ttf");
    pub(super) fn from_id(id: Option<f64>) -> Self {
        match id {
            Some(1.0) => Self::Sketch,
            Some(5.0) => Self::Excalifont,
            Some(3.0 | 8.0) => Self::Mono,
            _ => Self::Sans,
        }
    }
}
