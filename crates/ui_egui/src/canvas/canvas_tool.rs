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
    pub const ITEMS: [(Self, &'static str, &'static str); 11] = [
        (Self::Hand, "Hand", "H"),
        (Self::Select, "Select", "V / 1"),
        (
            Self::Draw(CanvasElementKind::Rectangle),
            "Rectangle",
            "R / 2",
        ),
        (Self::Draw(CanvasElementKind::Diamond), "Diamond", "D / 3"),
        (Self::Draw(CanvasElementKind::Ellipse), "Ellipse", "O / 4"),
        (Self::Draw(CanvasElementKind::Arrow), "Arrow", "A / 5"),
        (Self::Draw(CanvasElementKind::Line), "Line", "L / 6"),
        (Self::Draw(CanvasElementKind::Freedraw), "Draw", "P / 7"),
        (Self::Draw(CanvasElementKind::Text), "Text", "T / 8"),
        (Self::Draw(CanvasElementKind::Image), "Image", "9"),
        (Self::Erase, "Eraser", "E / 0"),
    ];
    pub fn shortcut(key: Key) -> Option<Self> {
        Some(match key {
            Key::H => Self::Hand,
            Key::V | Key::Num1 => Self::Select,
            Key::R | Key::Num2 => Self::Draw(CanvasElementKind::Rectangle),
            Key::D | Key::Num3 => Self::Draw(CanvasElementKind::Diamond),
            Key::O | Key::Num4 => Self::Draw(CanvasElementKind::Ellipse),
            Key::A | Key::Num5 => Self::Draw(CanvasElementKind::Arrow),
            Key::L | Key::Num6 => Self::Draw(CanvasElementKind::Line),
            Key::P | Key::X | Key::Num7 => Self::Draw(CanvasElementKind::Freedraw),
            Key::T | Key::Num8 => Self::Draw(CanvasElementKind::Text),
            Key::Num9 => Self::Draw(CanvasElementKind::Image),
            Key::E | Key::Num0 => Self::Erase,
            _ => return None,
        })
    }
}
