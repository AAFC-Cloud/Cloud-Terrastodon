use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use super::CanvasTextAlign;
use super::canvas_label::arrow_anchor;
use super::canvas_text_layout::CanvasTextLayout;
use eyre::Result;
use facet::Facet;

/// Cached display of a JSON Canvas edge label. This stays part of its
/// original edge, with no second element ID or change to its stored label.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CanvasEdgeCaption {
    pub text: String,
    pub bounds: CanvasRect,
}

impl CanvasElement {
    pub(super) fn layout_edge_caption(&mut self) -> Result<()> {
        self.edge_caption = None;
        if !self.json_edge || self.angle != 0. || !self.kind.is_path() {
            return Ok(());
        }
        let Some(text) = self.text.as_deref().filter(|s| !s.is_empty()) else {
            return Ok(());
        };
        let (layout, _) = CanvasTextLayout::for_container(
            CanvasElementKind::Arrow,
            self.bounds,
            text,
            self.font_size,
            self.line_height,
            self.typeface,
        )?;
        let [x, y] = arrow_anchor(self, Some(0.5));
        let bounds = CanvasRect {
            x: x - layout.width * 0.5,
            y: y - layout.height * 0.5,
            width: layout.width,
            height: layout.height,
        };
        bounds.validate()?;
        self.edge_caption = Some(Box::new(CanvasEdgeCaption {
            text: layout.text,
            bounds,
        }));
        Ok(())
    }

    /// An inline edge caption and a separate bound text element share the
    /// same line alignment, background mask and font metrics in every view.
    pub fn display_text(&self) -> Option<&str> {
        self.edge_caption
            .as_ref()
            .map(|caption| caption.text.as_str())
            .or(self.text.as_deref())
    }

    pub fn text_align(&self) -> Option<CanvasTextAlign> {
        if self.edge_caption.is_some() {
            Some(CanvasTextAlign::Center)
        } else {
            self.label.as_ref().map(|label| label.alignment[0])
        }
    }

    pub fn on_arrow(&self) -> bool {
        self.edge_caption.is_some() || self.label.as_ref().is_some_and(|label| label.on_arrow)
    }
}

cloud_terrastodon_registry::register_thing!(CanvasEdgeCaption);
