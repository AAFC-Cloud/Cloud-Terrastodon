use super::CanvasAssets;
use super::CanvasIconKey;
use super::CanvasImage;
use super::CanvasImageMime;
use super::CanvasImageWidth;
use super::CanvasRaster;
use super::CanvasSnapshot;
use super::CanvasStore;
use eyre::Result;
use facet::Facet;
use nucleo::Config;
use nucleo::Matcher;
use nucleo::Utf32Str;
use nucleo::pattern::CaseMatching;
use nucleo::pattern::Normalization;
use nucleo::pattern::Pattern;

/// A linked CT icon. Use its catalog identifier for unambiguous
/// command-line insertion. The icon artwork is retained as an ordinary asset.
#[derive(Debug, Clone, Facet, PartialEq, Eq)]
pub struct CanvasIcon {
    pub key: CanvasIconKey,
    pub name: String,
    pub category: String,
}

impl CanvasIcon {
    pub fn search(query: &str) -> Result<Vec<Self>> {
        let pattern = Pattern::parse(query.trim(), CaseMatching::Ignore, Normalization::Smart);
        let mut matcher = Matcher::new(Config::DEFAULT);
        let mut buffer = Vec::new();
        let mut hits: Vec<_> = CanvasIconKey::icons()?
            .filter_map(|item| {
                let row = format!("{} {} {}", item.name, item.category, item.key);
                let score = pattern.score(Utf32Str::new(&row, &mut buffer), &mut matcher)?;
                Some((score, item))
            })
            .collect();
        hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.name.cmp(&b.1.name)));
        Ok(hits.into_iter().map(|(_, icon)| icon.clone()).collect())
    }

    pub fn insert(
        store: &CanvasStore,
        base: &CanvasSnapshot,
        key: CanvasIconKey,
        center: [f64; 2],
        width: Option<CanvasImageWidth>,
    ) -> Result<CanvasSnapshot> {
        let next = Self::prepare(&store.assets(), key)?.place(
            &base.document,
            center,
            width.or(Some(CanvasImageWidth::ICON)),
        )?;
        store.commit(base, next, "Insert icon")
    }

    pub fn prepare(assets: &CanvasAssets, key: CanvasIconKey) -> Result<CanvasImage> {
        let (mime, bytes) = key.artwork()?;
        Self::prepare_artwork(assets, mime, bytes)
    }

    fn prepare_artwork(
        assets: &CanvasAssets,
        mime: CanvasImageMime,
        bytes: &[u8],
    ) -> Result<CanvasImage> {
        if mime == CanvasImageMime::Svg {
            return CanvasImage::vector(assets, std::str::from_utf8(bytes)?);
        }
        let (pixels, format) = CanvasRaster::decode(bytes)?;
        CanvasImage::save(assets, &pixels, bytes, format)
    }
}

cloud_terrastodon_registry::register_thing!(CanvasIcon);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasElementKind;
    use crate::CanvasScene;
    use eyre::eyre;

    #[test]
    fn registry_search_inserts_portable_vector_artwork() -> Result<()> {
        let icons = CanvasIcon::search("strg acct")?;
        let hit = icons.first().ok_or_else(|| eyre!("Storage icon missing"))?;
        assert_eq!(hit.name, "Storage account");
        let folder = tempfile::tempdir()?;
        let store = CanvasStore::new(folder.path().to_owned());
        let doc = store.create("Icons".parse()?, None, CanvasScene::blank()?)?;
        let placed = CanvasIcon::insert(&store, &doc, hit.key, doc.document.viewport.center, None)?;
        let item = placed.document.selected().unwrap();
        assert_eq!(item.kind, CanvasElementKind::Image);
        let json = placed.document.scene().excalidraw_json(&store.assets())?;
        let exported = CanvasScene::import_excalidraw(&json, &store.assets())?;
        let source = exported.asset(item.file_id.as_ref().unwrap()).unwrap();
        assert!(source.is_svg());
        assert_eq!(
            store.assets().read(source.digest().unwrap())?,
            hit.key.svg()?.as_bytes()
        );
        for icon in CanvasIcon::search("")? {
            let (mime, bytes) = icon.key.artwork()?;
            let raster = if mime == CanvasImageMime::Svg {
                CanvasRaster::svg(bytes, 64)?
            } else {
                CanvasRaster::decode(bytes)?.0
            };
            assert!(
                raster.bytes().as_chunks::<4>().0.iter().any(|px| px[3] > 0),
                "Empty icon {}",
                icon.key
            );
        }
        Ok(())
    }

    #[test]
    fn navigation_png_round_trips_as_original_bytes() -> Result<()> {
        let bytes = include_bytes!("../../tests/fixtures/excalidraw/smiley.png");
        let folder = tempfile::tempdir()?;
        let store = CanvasStore::new(folder.path().to_owned());
        let doc = store.create("Icons".parse()?, None, CanvasScene::blank()?)?;
        let image = CanvasIcon::prepare_artwork(&store.assets(), CanvasImageMime::Png, bytes)?;
        let placed = image.place(&doc.document, [0., 0.], Some(CanvasImageWidth::ICON))?;
        let json = placed.scene().excalidraw_json(&store.assets())?;
        let scene = CanvasScene::import_excalidraw(&json, &store.assets())?;
        let item = placed.selected().unwrap();
        let asset = scene.asset(item.file_id.as_ref().unwrap()).unwrap();
        assert!(!asset.is_svg());
        assert_eq!(
            store.assets().read(asset.digest().unwrap())?,
            bytes.as_slice()
        );
        Ok(())
    }
}
