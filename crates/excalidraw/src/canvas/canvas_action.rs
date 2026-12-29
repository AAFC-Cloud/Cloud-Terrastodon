use super::CanvasAlignment;
use super::CanvasBranchCount;
use super::CanvasBranchDirection;
use super::CanvasCardPresentation;
use super::CanvasDistribution;
use super::CanvasElementKind;
use super::CanvasImageFlip;
use super::CanvasLayerMove;
use super::CanvasOpacity;
use super::CanvasPathEnd;
use super::CanvasRect;
use super::CanvasResourceAddress;
use super::CanvasStyle;
use super::CanvasTypeface;
use super::CanvasViewport;
use crate::ExcalidrawArrowhead;
use crate::ExcalidrawElementId;
use crate::ExcalidrawStrokeStyle;
use facet::Facet;

/// Semantic editor input. Coordinates are in world units. Each insertion
/// selects its new element, so a following command can modify it without
/// knowing a generated ID. The same batch is one undo step in the UI and CLI.
#[derive(Debug, Clone, Facet, PartialEq)]
#[repr(u8)]
#[facet(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum CanvasAction {
    Shape {
        kind: CanvasElementKind,
        bounds: CanvasRect,
    },
    /// Create connected children in one undoable row or column.
    Branch {
        direction: CanvasBranchDirection,
        #[facet(default)]
        count: CanvasBranchCount,
    },
    Path {
        kind: CanvasElementKind,
        points: Vec<[f64; 2]>,
        #[facet(default)]
        curved: bool,
        #[facet(default)]
        bind: bool,
    },
    Text {
        at: [f64; 2],
        text: String,
    },
    /// Set the selected container's label. Empty text removes that label.
    Label {
        text: String,
    },
    /// Keep the current label as independent text.
    UnbindLabel,
    /// Change the selected text or its container's bound label.
    SetFont {
        family: CanvasTypeface,
    },
    Reference {
        at: [f64; 2],
        address: CanvasResourceAddress,
    },
    SetReference {
        address: CanvasResourceAddress,
    },
    /// Change the visible card without changing its navigation address.
    SetCard {
        presentation: CanvasCardPresentation,
    },
    Select {
        ids: Vec<ExcalidrawElementId>,
    },
    /// Select the outer groups containing the given elements.
    SelectGroups {
        ids: Vec<ExcalidrawElementId>,
    },
    /// Select intersecting elements in a world-space rectangle. By default
    /// include other unlocked members of the selected outer groups.
    SelectArea {
        bounds: CanvasRect,
        #[facet(default)]
        extend: bool,
        #[facet(default)]
        individual: bool,
    },
    SelectAll,
    Group,
    Ungroup,
    Align {
        direction: CanvasAlignment,
    },
    Distribute {
        direction: CanvasDistribution,
    },
    Move {
        delta: [f64; 2],
    },
    Resize {
        bounds: CanvasRect,
    },
    /// Absolute pixels in the original, unmirrored raster. Retained
    /// pixels stay in place as the visible frame changes.
    Crop {
        bounds: CanvasRect,
    },
    /// Change the source's top left pixel within a fixed crop frame.
    PanCrop {
        origin: [f64; 2],
    },
    ResetCrop,
    FlipImage {
        axis: CanvasImageFlip,
    },
    /// Insert immediately before the specified existing point.
    InsertPoint {
        index: usize,
        at: [f64; 2],
    },
    /// Only interior bends can be removed. Endpoints carry bindings.
    RemovePoint {
        index: usize,
    },
    SetPoint {
        index: usize,
        at: [f64; 2],
        #[facet(default)]
        bind: bool,
    },
    /// Set one end on the selected arrows. A null shape clears it.
    Arrowhead {
        at: CanvasPathEnd,
        shape: Option<ExcalidrawArrowhead>,
    },
    SetText {
        text: String,
    },
    Style {
        #[facet(default)]
        stroke: Option<String>,
        #[facet(default)]
        fill: Option<String>,
        #[facet(default)]
        weight: Option<f64>,
        #[facet(default)]
        pattern: Option<ExcalidrawStrokeStyle>,
        #[facet(default)]
        rounded: Option<bool>,
        /// Percentage in the Excalidraw 0..=100 range.
        #[facet(default)]
        opacity: Option<CanvasOpacity>,
    },
    /// Paint the selection from a snapshot, even after closing the source.
    PasteStyle {
        style: Box<CanvasStyle>,
    },
    Layer {
        direction: CanvasLayerMove,
    },
    Duplicate {
        delta: [f64; 2],
    },
    Delete,
    /// Reveal a live element without selecting, changing or unlocking it.
    Reveal {
        id: ExcalidrawElementId,
    },
    View {
        viewport: CanvasViewport,
    },
    Fit {
        #[facet(default)]
        selection: bool,
        #[facet(default)]
        zoom_in: bool,
    },
}

impl CanvasAction {
    pub fn label(actions: &[Self]) -> &'static str {
        match actions {
            [CanvasAction::Shape { .. }] => "Draw shape",
            [CanvasAction::Branch { .. }] => "Add flowchart branch",
            [CanvasAction::Path { .. }] => "Draw path",
            [CanvasAction::Text { .. }] => "Add text",
            [CanvasAction::Label { text }] if text.trim().is_empty() => "Remove label",
            [CanvasAction::Label { .. }] => "Edit label",
            [CanvasAction::UnbindLabel] => "Unbind label",
            [CanvasAction::Reference { .. }] => "Insert reference",
            [CanvasAction::SetReference { .. }] => "Edit reference",
            [CanvasAction::SetCard { .. }] => "Edit reference card",
            [CanvasAction::Style { .. }] => "Change style",
            [CanvasAction::PasteStyle { .. }] => "Paste style",
            [CanvasAction::Move { .. }] => "Move",
            [CanvasAction::Group] => "Group",
            [CanvasAction::Align { .. }] => "Align",
            [CanvasAction::Distribute { .. }] => "Distribute",
            [CanvasAction::Ungroup] => "Ungroup",
            [CanvasAction::Layer { .. }] => "Change layer order",
            [CanvasAction::Delete] => "Delete",
            [CanvasAction::Resize { .. }] => "Resize",
            [CanvasAction::Crop { .. }] => "Crop image",
            [CanvasAction::PanCrop { .. }] => "Reposition image",
            [CanvasAction::ResetCrop] => "Reset crop",
            [CanvasAction::FlipImage { .. }] => "Flip image",
            [CanvasAction::SetPoint { .. }] => "Edit path",
            [CanvasAction::InsertPoint { .. }] => "Add bend",
            [CanvasAction::RemovePoint { .. }] => "Remove bend",
            [CanvasAction::Arrowhead { .. }] => "Change arrowhead",
            [CanvasAction::SetFont { .. }] => "Change font",
            [CanvasAction::SetText { .. }] => "Edit text",
            [CanvasAction::Duplicate { .. }] => "Duplicate",
            _ => "Edit canvas",
        }
    }
}

cloud_terrastodon_registry::register_thing!(CanvasAction);
