use eframe::egui::Id;
use std::borrow::Cow;

/// The distinct identity and display label of a group in a reflected table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReflectedTableGroup {
    pub id: Id,
    pub label: String,
    /// Column containing the displayed group value, if the table exposes it.
    pub field: Option<Cow<'static, str>>,
}
