use facet::Facet;

/// The sections shown in the keyboard guide, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum CanvasShortcutSection {
    Tools,
    Drawing,
    Selection,
    Edit,
    Layout,
    Layers,
    View,
}

impl CanvasShortcutSection {
    pub fn title(self) -> &'static str {
        match self {
            Self::Tools => "Tools",
            Self::Drawing => "Drawing",
            Self::Selection => "Selection",
            Self::Edit => "Edit",
            Self::Layout => "Layout",
            Self::Layers => "Layers",
            Self::View => "View",
        }
    }
}

cloud_terrastodon_registry::register_thing!(CanvasShortcutSection);
