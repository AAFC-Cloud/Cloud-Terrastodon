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

cloud_terrastodon_registry::register_thing!(ExcalidrawArrowhead);
