use super::CanvasScene;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::set;
use eyre::Result;
use facet::Facet;
#[allow(
    clippy::disallowed_types,
    reason = "Only used for typed objects already serialized by Facet for this revision."
)]
use facet_json::RawJson;
use std::fmt;
use std::fmt::Debug;
use std::fmt::Formatter;
use std::mem;
use std::sync::Arc;

#[allow(
    clippy::disallowed_types,
    reason = "Retain only complete, Facet-encoded element objects at the managed JSON boundary."
)]
type EncodedElements = Vec<RawJson<'static>>;

/// Serialization of the most recent scene in this editor. Keep at most one
/// set of encoded objects. Saving another branch is safe, since a slot is
/// reused only when it still describes that exact element or file.
/// Mirror the order and Facet attributes of CanvasScene exactly. The disk
/// format and every saved revision are independent of this cache.
#[derive(Default, Facet)]
pub(super) struct CanvasSceneEncoding {
    header: SceneFields,
    elements: EncodedElements,
    files: SceneFields,
    had_files: bool,
    #[facet(skip, opaque, default)]
    source: Option<Arc<CanvasScene>>,
}

impl Debug for CanvasSceneEncoding {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("CanvasSceneEncoding")
            .field("elements", &self.elements.len())
            .field("files", &self.files.len())
            .finish_non_exhaustive()
    }
}

impl CanvasSceneEncoding {
    pub fn encode(&mut self, scene: &Arc<CanvasScene>) -> Result<String> {
        // Drop all partially built data on error or unwind. A new save
        // always starts with either a complete encoding or an empty one.
        let mut next = mem::take(self);
        let json = next.update(scene)?;
        *self = next;
        Ok(json)
    }

    fn update(&mut self, scene: &Arc<CanvasScene>) -> Result<String> {
        let CanvasScene {
            header,
            elements,
            files,
            had_files,
        } = scene.as_ref();
        let previous = self.source.take();
        self.header.clone_from(header);
        self.had_files = *had_files;
        self.elements.truncate(elements.len());
        // Release excess storage after a large deletion. Vec can double
        // on a push, so wait for a 4x gap to avoid repeated reallocations.
        if elements.len() < self.elements.capacity() / 4 {
            self.elements.shrink_to_fit();
        }
        for (i, element) in elements.iter().enumerate() {
            if previous
                .as_ref()
                .and_then(|old| old.elements.get(i))
                .is_some_and(|old| old.shares_fields(element))
            {
                continue;
            }
            #[allow(
                clippy::disallowed_types,
                reason = "Copy a freshly serialized object into the revision array without re-encoding."
            )]
            let data = RawJson::from_owned(facet_json::to_string(element)?);
            if let Some(slot) = self.elements.get_mut(i) {
                *slot = data;
            } else {
                self.elements.push(data);
            }
        }
        self.files.retain(|id, _| files.contains_key(id));
        for (id, file) in files {
            if previous.as_ref().and_then(|old| old.files.get(id)) != Some(file) {
                set(&mut self.files, id, file)?;
            }
        }
        let json = facet_json::to_string(self)?;
        self.source = Some(Arc::clone(scene));
        Ok(json)
    }
}

#[cfg(test)]
mod tests {
    use super::CanvasSceneEncoding;
    use crate::CanvasAsset;
    use crate::CanvasImage;
    use crate::CanvasImageMime;
    use crate::CanvasRaster;
    use crate::CanvasScene;
    use crate::CanvasStore;
    use crate::interactive_scene_fields::set;
    use eyre::Result;
    use std::sync::Arc;

    #[test]
    fn the_same_file_key_can_refer_to_different_originals() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let assets = CanvasStore::new(temp.path().to_owned()).assets();
        let mut cache = CanvasSceneEncoding::default();
        let mut scene = Arc::new(CanvasScene::blank()?);
        let key = "user-supplied file id";
        for r in [42, 91, 42] {
            let image = CanvasImage::paste(
                &assets,
                &CanvasRaster::from_rgba(1, 1, vec![r, 50, 25, 255])?,
            )?;
            let file = CanvasAsset::new(key, *image.digest(), CanvasImageMime::Png)?;
            let current = Arc::make_mut(&mut scene);
            set(&mut current.header, "vendor color", &r)?;
            current.files.insert(key.into(), file);
            assert_eq!(cache.encode(&scene)?, facet_json::to_string(&*scene)?);
        }
        Arc::make_mut(&mut scene).files.clear();
        for present in [false, true] {
            Arc::make_mut(&mut scene).had_files = present;
            assert_eq!(cache.encode(&scene)?, facet_json::to_string(&*scene)?);
        }
        Ok(())
    }
}
