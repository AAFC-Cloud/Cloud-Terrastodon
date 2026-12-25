use facet::Facet;

/// An [Excalidraw arrow terminal](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/element/src/types.ts#L342-L367).
/// A plain endpoint is represented by JSON null.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[repr(u8)]
#[facet(rename_all = "snake_case")]
pub enum ExcalidrawArrowhead {
    Arrow,
    Bar,
    Circle,
    CircleOutline,
    Triangle,
    TriangleOutline,
    Diamond,
    DiamondOutline,
    CardinalityOne,
    CardinalityMany,
    CardinalityOneOrMany,
    CardinalityExactlyOne,
    CardinalityZeroOrOne,
    CardinalityZeroOrMany,
}

impl ExcalidrawArrowhead {
    /// All endpoint choices in picker order, including no decoration.
    pub const CHOICES: [Option<Self>; 15] = [
        None,
        Some(Self::Arrow),
        Some(Self::Bar),
        Some(Self::Circle),
        Some(Self::Triangle),
        Some(Self::Diamond),
        Some(Self::CircleOutline),
        Some(Self::TriangleOutline),
        Some(Self::DiamondOutline),
        Some(Self::CardinalityOne),
        Some(Self::CardinalityMany),
        Some(Self::CardinalityOneOrMany),
        Some(Self::CardinalityExactlyOne),
        Some(Self::CardinalityZeroOrOne),
        Some(Self::CardinalityZeroOrMany),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Arrow => "Arrow",
            Self::Bar => "Bar",
            Self::Circle => "Circle",
            Self::Triangle => "Triangle",
            Self::Diamond => "Diamond",
            Self::CircleOutline => "Open circle",
            Self::TriangleOutline => "Open triangle",
            Self::DiamondOutline => "Open diamond",
            Self::CardinalityOne => "One",
            Self::CardinalityMany => "Many",
            Self::CardinalityOneOrMany => "One or many",
            Self::CardinalityExactlyOne => "Exactly one",
            Self::CardinalityZeroOrOne => "Zero or one",
            Self::CardinalityZeroOrMany => "Zero or many",
        }
    }
}

cloud_terrastodon_registry::register_thing!(ExcalidrawArrowhead);
