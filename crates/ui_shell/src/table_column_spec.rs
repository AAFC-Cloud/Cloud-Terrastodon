/// Column identity and default sizing metadata shared between table header
/// reordering and Excel-style cascade resizing.
#[derive(Clone, Copy, Debug)]
pub struct TableColumnSpec<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub default_width: f32,
    pub fill_remainder: bool,
}

impl<'a> TableColumnSpec<'a> {
    #[must_use]
    pub const fn new(key: &'a str, label: &'a str, default_width: f32) -> Self {
        Self {
            key,
            label,
            default_width,
            fill_remainder: false,
        }
    }

    #[must_use]
    pub const fn fill_remainder(mut self) -> Self {
        self.fill_remainder = true;
        self
    }
}
