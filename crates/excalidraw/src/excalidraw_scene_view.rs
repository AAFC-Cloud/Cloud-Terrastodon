use crate::interactive_scene_fields::SceneFieldViews;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::envelope_type;
use eyre::Context;
use eyre::Result;
use eyre::eyre;

/// Read the [scene envelope](https://docs.excalidraw.com/docs/codebase/json-schema)
/// while keeping `files` in the input buffer. Discovery only counts elements.
/// A managed import detaches originals before retaining the other root fields.
pub(crate) struct ExcalidrawSceneView<'a> {
    pub header: SceneFieldViews<'a>,
    pub elements: Vec<SceneFields>,
}

impl<'a> ExcalidrawSceneView<'a> {
    pub fn read(json: &'a str) -> Result<Self> {
        Self::if_scene(json)?
            .ok_or_else(|| eyre!("expected an Excalidraw JSON scene (type = excalidraw)"))
    }

    pub fn if_scene(json: &'a str) -> Result<Option<Self>> {
        let mut header: SceneFieldViews<'a> =
            facet_json::from_str_borrowed(json.trim_start_matches('\u{feff}'))
                .wrap_err("reading Excalidraw document object")?;
        if envelope_type(&header).as_deref() != Some("excalidraw") {
            return Ok(None);
        }
        let elements = header
            .remove("elements")
            .ok_or_else(|| eyre!("drawing has no elements array"))?;
        let elements =
            facet_json::from_str(elements.as_str()).wrap_err("reading Excalidraw elements")?;
        Ok(Some(Self { header, elements }))
    }
}
