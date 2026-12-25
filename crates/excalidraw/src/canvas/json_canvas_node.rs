use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use super::CanvasResourceAddress;
use super::JsonCanvasBackgroundStyle;
use super::JsonCanvasNodeKind;
use super::canvas_document::new_record;
use super::json_canvas::canvas_color;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::token;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;

/// A [JSON Canvas node](https://jsoncanvas.org/spec/1.0/#nodes).
/// File references, including group backgrounds, are never dereferenced.
#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(rename_all = "camelCase")]
pub struct JsonCanvasNode {
    pub id: ExcalidrawElementId,
    #[facet(rename = "type")]
    pub kind: JsonCanvasNodeKind,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub text: Option<String>,
    pub label: Option<String>,
    pub color: Option<String>,
    pub file: Option<String>,
    pub subpath: Option<String>,
    pub url: Option<String>,
    pub background: Option<String>,
    pub background_style: Option<JsonCanvasBackgroundStyle>,
}

impl JsonCanvasNode {
    pub(super) const RESOURCE_MARKER: &str = "ctResourceReference";

    /// An optional extension of a standard text node. Never infer an address
    /// from a URL, a file path, or the wording of an unmarked text node.
    pub(super) fn resource_address<'a>(&'a self, original: &SceneFields) -> Option<&'a str> {
        if self.kind != JsonCanvasNodeKind::Text
            || token(original, Self::RESOURCE_MARKER) != Some("true")
            || token(original, "text").is_none_or(|raw| !raw.starts_with('"'))
        {
            return None;
        }
        self.text
            .as_deref()
            .filter(|address| CanvasResourceAddress::valid(address))
    }

    /// Keep dormant metadata on an unedited record, but do not let editing
    /// ordinary writing or choosing a lossy conversion promote it to a CT card.
    pub(super) fn write_text(
        original: &mut SceneFields,
        item: &CanvasElement,
        text: &str,
        allow_change: bool,
    ) -> Result<()> {
        if item.resource_address().is_none() {
            let marked = token(original, Self::RESOURCE_MARKER) == Some("true");
            if item.reference.as_deref().is_some() || (marked && CanvasResourceAddress::valid(text))
            {
                ensure!(
                    allow_change,
                    "Conflicting reference text on {}. Keep the Excalidraw source or allow lossy export of the visible text.",
                    item.id.0
                );
                if marked {
                    original.remove(Self::RESOURCE_MARKER);
                }
            }
        }
        set(original, "text", &text)
    }

    pub(super) fn validate(&self) -> Result<()> {
        ensure!(
            !self.id.0.is_empty() && self.width > 0 && self.height > 0,
            "Invalid node ID or dimensions for {}",
            self.id.0
        );
        // A rounded world coordinate, or cancellation at the far edge,
        // cannot later be serialized as the original integer rectangle.
        for (start, size) in [(self.x, self.width), (self.y, self.height)] {
            let origin = start as f64;
            let far = origin + size as f64;
            ensure!(
                origin as i128 == i128::from(start) && (far - origin) as i128 == i128::from(size),
                "Cannot represent the integer bounds of node {} exactly",
                self.id.0
            );
        }
        Ok(())
    }

    pub(super) fn bounds(&self) -> CanvasRect {
        CanvasRect {
            x: self.x as f64,
            y: self.y as f64,
            width: self.width as f64,
            height: self.height as f64,
        }
    }

    pub(super) fn record(
        &self,
        original: &SceneFields,
        image: Option<SceneFields>,
    ) -> Result<SceneFields> {
        let mut custom = SceneFields::new();
        set(&mut custom, "ctJsonNode", original)?;
        if let Some(address) = self.resource_address(original) {
            set(&mut custom, "ctReference", &address)?;
        }
        let mut fields = match image {
            Some(fields) => fields,
            None => self.card(&mut custom)?,
        };
        set(&mut fields, "id", &self.id)?;
        set(&mut fields, "customData", &custom)?;
        if let Some(color) = &self.color {
            set(&mut fields, "strokeColor", &canvas_color(color))?;
        }
        Ok(fields)
    }

    fn card(&self, custom: &mut SceneFields) -> Result<SceneFields> {
        let kind = if self.kind == JsonCanvasNodeKind::Group {
            CanvasElementKind::Rectangle
        } else {
            CanvasElementKind::Text
        };
        let mut fields = new_record(kind, self.bounds())?;
        let text = match self.kind {
            JsonCanvasNodeKind::Group => self.label.clone().unwrap_or_default(),
            JsonCanvasNodeKind::Text => self
                .text
                .clone()
                .ok_or_else(|| eyre!("Text node {} needs text", self.id.0))?,
            JsonCanvasNodeKind::File => {
                let file = self
                    .file
                    .as_ref()
                    .ok_or_else(|| eyre!("File node {} needs a file", self.id.0))?;
                format!("{file}{}", self.subpath.as_deref().unwrap_or_default())
            }
            JsonCanvasNodeKind::Link => self
                .url
                .clone()
                .ok_or_else(|| eyre!("Link node {} needs a URL", self.id.0))?,
        };
        if matches!(
            self.kind,
            JsonCanvasNodeKind::File | JsonCanvasNodeKind::Link
        ) {
            set(custom, "ctReference", &text)?;
        }
        if self.kind == JsonCanvasNodeKind::Group {
            set(custom, "ctCaption", &text)?;
        } else {
            set(&mut fields, "text", &text)?;
            set(&mut fields, "originalText", &text)?;
            set(&mut fields, "fontSize", &18.)?;
            set(&mut fields, "fontFamily", &2)?;
            set(&mut fields, "lineHeight", &1.25)?;
            set(&mut fields, "textAlign", &"left")?;
            set(&mut fields, "verticalAlign", &"top")?;
            set(&mut fields, "autoResize", &false)?;
        }
        Ok(fields)
    }
}
