use super::CanvasAssets;
use super::CanvasIconKey;
use super::CanvasImage;
use super::CanvasImageMime;
use super::CanvasImageWidth;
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

/// A linked, pure CT icon projection. Use its type identifier for unambiguous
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
        let svg = key.svg()?;
        let bounds = CanvasImage::placement(
            CanvasImage::vector_size(svg)?,
            base.document.viewport,
            center,
            width.or(Some(CanvasImageWidth::ICON)),
        )?;
        let next = base.document.insert_image(
            &store.assets(),
            svg.as_bytes(),
            CanvasImageMime::Svg,
            bounds,
        )?;
        store.commit(base, next, "Insert icon")
    }

    pub fn prepare(assets: &CanvasAssets, key: CanvasIconKey) -> Result<CanvasImage> {
        CanvasImage::vector(assets, key.svg()?)
    }
}

cloud_terrastodon_registry::register_thing!(CanvasIcon);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasElementKind;
    use crate::CanvasRaster;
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
            let raster = CanvasRaster::svg(icon.key.svg()?.as_bytes(), 64)?;
            assert!(
                raster.bytes().as_chunks::<4>().0.iter().any(|px| px[3] > 0),
                "Empty icon {}",
                icon.key
            );
        }
        Ok(())
    }
}
