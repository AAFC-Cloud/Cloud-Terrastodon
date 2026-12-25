use super::CanvasAssetDigest;
use super::CanvasAssets;
use super::CanvasDocument;
use super::CanvasElementKind;
use super::CanvasImageStatus;
use crate::ExcalidrawElementId;
use eyre::Result;
use facet::Facet;
use std::collections::HashMap;
use teamy_cancellation::CancellationScope;

/// Elements using the same original share a report entry, in first-use order.
/// A missing original is local to that entry and never hides healthy images.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CanvasImageCheck {
    pub digest: Option<CanvasAssetDigest>,
    pub elements: Vec<ExcalidrawElementId>,
    pub status: CanvasImageStatus,
}

impl CanvasAssets {
    pub fn check_images(
        &self,
        doc: &CanvasDocument,
        current_view: bool,
        scope: &CancellationScope,
    ) -> Result<Vec<CanvasImageCheck>> {
        let mut checks: Vec<CanvasImageCheck> = Vec::new();
        let mut seen: HashMap<_, usize> = HashMap::new();
        let bounds = doc.viewport.bounds();
        for item in &doc.drawing().elements {
            scope.bail_if_cancelled()?;
            if item.kind != CanvasElementKind::Image
                || (current_view && !item.visible_bounds().intersects(bounds))
            {
                continue;
            }
            let asset = item.file_id.as_deref().and_then(|id| doc.scene().asset(id));
            let digest = asset.and_then(|source| source.digest()).copied();
            let status = if let (Some(asset), Some(digest)) = (asset, digest) {
                let key = (digest, asset.is_svg());
                if let Some(&index) = seen.get(&key) {
                    checks[index].elements.push(item.id.clone());
                    continue;
                }
                seen.insert(key, checks.len());
                CanvasImageStatus::read(self, &digest, asset.is_svg()).unwrap_or_else(|error| {
                    CanvasImageStatus::Unavailable {
                        reason: format!("{error:#}"),
                    }
                })
            } else {
                CanvasImageStatus::Unavailable {
                    reason: CanvasImageStatus::NO_SOURCE.into(),
                }
            };
            checks.push(CanvasImageCheck {
                digest,
                elements: vec![item.id.clone()],
                status,
            });
        }
        Ok(checks)
    }
}

cloud_terrastodon_registry::register_thing!(CanvasImageCheck);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasImageMime;
    use crate::CanvasRect;
    use crate::CanvasScene;
    use crate::CanvasStore;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn checks_group_sources_skip_offscreen_damage_and_leave_previews_alone() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let assets = CanvasStore::new(dir.path().to_owned()).assets();
        let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
        let png = include_bytes!("../../tests/fixtures/excalidraw/smiley.png");
        let bounds = CanvasRect::between([0., 0.], [48., 48.]);
        for x in [0., 128., 12_000.] {
            doc = doc.insert_image(
                &assets,
                png,
                CanvasImageMime::Png,
                bounds.translated([x, 0.]),
            )?;
        }
        let bad = b"unsupported data";
        doc = doc.insert_image(
            &assets,
            bad,
            CanvasImageMime::Png,
            bounds.translated([12_000., 66.]),
        )?;
        let prior = doc.clone();
        CancellationToken::new().with_scope(|scope| {
            let visible = assets.check_images(&doc, true, &scope)?;
            assert_eq!(visible.len(), 1);
            assert_eq!(visible[0].elements.len(), 2);
            assert!(matches!(visible[0].status, CanvasImageStatus::Raster { mime: CanvasImageMime::Png, .. }));
            let all = assets.check_images(&doc, false, &scope)?;
            assert_eq!(all.len(), 2);
            assert_eq!(all[0].elements.len(), 3);
            assert_eq!(all[1].elements, doc.selection);
            assert!(matches!(&all[1].status, CanvasImageStatus::Unavailable { reason } if reason.contains("Unrecognized")));
            std::fs::write(assets.path(&CanvasAssetDigest::of(png)), b"unreadable original")?;
            let checked = assets.check_images(&doc, true, &scope)?;
            assert!(matches!(&checked[0].status, CanvasImageStatus::Unavailable { reason } if reason.contains("integrity verification")));
            assert!(doc.same_content(&prior));
            assert!(!assets.preview_directory().exists());
            Ok(())
        })
    }
}
