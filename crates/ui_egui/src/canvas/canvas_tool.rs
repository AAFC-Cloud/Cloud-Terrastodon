use cloud_terrastodon_excalidraw::CanvasElementKind;
use eframe::egui::Key;

/// Native editing tools and their unmodified upstream shortcuts.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum CanvasTool {
    #[default]
    Select,
    Hand,
    Draw(CanvasElementKind),
    Erase,
}

impl CanvasTool {
    /// The toolbar, key handler and shortcut reference use the same bindings.
    pub const ITEMS: [(Self, &'static str, &'static [Key]); 11] = [
        (Self::Hand, "Hand", &[Key::H]),
        (Self::Select, "Select", &[Key::V, Key::Num1]),
        (
            Self::Draw(CanvasElementKind::Rectangle),
            "Rectangle",
            &[Key::R, Key::Num2],
        ),
        (
            Self::Draw(CanvasElementKind::Diamond),
            "Diamond",
            &[Key::D, Key::Num3],
        ),
        (
            Self::Draw(CanvasElementKind::Ellipse),
            "Ellipse",
            &[Key::O, Key::Num4],
        ),
        (
            Self::Draw(CanvasElementKind::Arrow),
            "Arrow",
            &[Key::A, Key::Num5],
        ),
        (
            Self::Draw(CanvasElementKind::Line),
            "Line",
            &[Key::L, Key::Num6],
        ),
        (
            Self::Draw(CanvasElementKind::Freedraw),
            "Draw",
            &[Key::P, Key::X, Key::Num7],
        ),
        (
            Self::Draw(CanvasElementKind::Text),
            "Text",
            &[Key::T, Key::Num8],
        ),
        (Self::Draw(CanvasElementKind::Image), "Image", &[Key::Num9]),
        (Self::Erase, "Eraser", &[Key::E, Key::Num0]),
    ];

    pub fn shortcut(key: Key) -> Option<Self> {
        Self::ITEMS
            .into_iter()
            .find_map(|(tool, _, keys)| keys.contains(&key).then_some(tool))
    }

    pub fn key_names(keys: &[Key]) -> String {
        keys.iter()
            .map(|key| key.name())
            .collect::<Vec<_>>()
            .join(" / ")
    }
}
