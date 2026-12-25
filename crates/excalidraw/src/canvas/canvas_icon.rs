use super::CanvasAssets;
use super::CanvasImage;
use super::CanvasImageMime;
use super::CanvasSnapshot;
use super::CanvasStore;
use cloud_terrastodon_iconography::registered_svg_functions;
use cloud_terrastodon_iconography_azure as _;
use cloud_terrastodon_iconography_azure_devops as _;
use cloud_terrastodon_registry::ArbitraryBytes;
use cloud_terrastodon_registry::FunctionTraitContract;
use cloud_terrastodon_registry::explicit_arbitrary_registrations;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use nucleo::Config;
use nucleo::Matcher;
use nucleo::Utf32Str;
use nucleo::pattern::CaseMatching;
use nucleo::pattern::Normalization;
use nucleo::pattern::Pattern;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// A linked, pure CT icon projection. Use its type identifier for unambiguous
/// command-line insertion. The icon artwork is retained as an ordinary asset.
#[derive(Debug, Clone, Facet, PartialEq, Eq)]
pub struct CanvasIcon {
    pub key: String,
    pub name: String,
    pub category: String,
}

type Catalog = BTreeMap<String, (CanvasIcon, Cow<'static, str>)>;

impl CanvasIcon {
    fn linked() -> Result<Catalog> {
        let mut entries = Catalog::new();
        let functions: Vec<_> = registered_svg_functions().collect();
        for svg in functions
            .iter()
            .filter(|f| f.trait_contract == FunctionTraitContract::Other("SvgIcon::svg"))
        {
            let shape = svg.input_shape;
            // Only zero-sized, statically packaged icons can be constructed
            // without additional user input or invented runtime parameters.
            if !shape.layout.sized_layout().is_ok_and(|l| l.size() == 0) {
                continue;
            }
            let key = shape.type_identifier.to_owned();
            let constructor = explicit_arbitrary_registrations()
                .iter()
                .find(|r| r.output_shape.is_shape(shape))
                .ok_or_else(|| eyre!("Missing icon constructor for {key}"))?;
            let instance = constructor.generate(&mut ArbitraryBytes::default())?;
            let project = |contract: &'static str| -> Result<Cow<'static, str>> {
                let projection = functions
                    .iter()
                    .find(|f| {
                        f.input_shape.is_shape(shape)
                            && f.trait_contract == FunctionTraitContract::Other(contract)
                    })
                    .ok_or_else(|| eyre!("Missing {contract} for {key}"))?;
                let value = projection.invoke_ref_boxed(instance.as_ref())?;
                Ok(*value
                    .downcast::<Cow<'static, str>>()
                    .map_err(|_| eyre!("Invalid icon projection for {key}"))?)
            };
            let icon = Self {
                key: key.clone(),
                name: project("SvgIcon::name")?.into_owned(),
                category: project("SvgIcon::category")?.into_owned(),
            };
            ensure!(
                entries
                    .insert(key.clone(), (icon, project("SvgIcon::svg")?))
                    .is_none(),
                "Ambiguous icon key {key}"
            );
        }
        Ok(entries)
    }

    fn catalog() -> Result<&'static Catalog> {
        static ICONS: OnceLock<Result<Catalog, String>> = OnceLock::new();
        ICONS
            .get_or_init(|| Self::linked().map_err(|e| format!("{e:#}")))
            .as_ref()
            .map_err(|e| eyre!("{e}"))
    }

    pub fn search(query: &str) -> Result<Vec<Self>> {
        let pattern = Pattern::parse(query.trim(), CaseMatching::Ignore, Normalization::Smart);
        let mut matcher = Matcher::new(Config::DEFAULT);
        let mut buffer = Vec::new();
        let mut hits: Vec<_> = Self::catalog()?
            .values()
            .filter_map(|(item, _)| {
                let row = format!("{} {} {}", item.name, item.category, item.key);
                let score = pattern.score(Utf32Str::new(&row, &mut buffer), &mut matcher)?;
                Some((score, item))
            })
            .collect();
        hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.name.cmp(&b.1.name)));
        Ok(hits.into_iter().map(|(_, icon)| icon.clone()).collect())
    }

    pub fn svg(key: &str) -> Result<&'static str> {
        Self::catalog()?
            .get(key)
            .map(|(_, svg)| svg.as_ref())
            .ok_or_else(|| {
                eyre!("Unknown canvas icon {key}. Use excalidraw icons to find its key.")
            })
    }

    pub fn insert(
        store: &CanvasStore,
        base: &CanvasSnapshot,
        key: &str,
        center: [f64; 2],
        width: Option<f64>,
    ) -> Result<CanvasSnapshot> {
        let svg = Self::svg(key)?;
        let bounds = CanvasImage::placement(
            CanvasImage::vector_size(svg)?,
            base.document.viewport,
            center,
            width.or(Some(CanvasImage::ICON_WIDTH)),
        )?;
        let next = base.document.insert_image(
            &store.assets(),
            svg.as_bytes(),
            CanvasImageMime::Svg,
            bounds,
        )?;
        store.commit(base, next, "Insert icon")
    }

    pub fn prepare(assets: &CanvasAssets, key: &str) -> Result<CanvasImage> {
        CanvasImage::vector(assets, Self::svg(key)?)
    }
}

cloud_terrastodon_registry::register_thing!(CanvasIcon);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasElementKind;
    use crate::CanvasRaster;
    use crate::CanvasScene;

    #[test]
    fn registry_search_inserts_portable_vector_artwork() -> Result<()> {
        let icons = CanvasIcon::search("strg acct")?;
        let hit = icons.first().ok_or_else(|| eyre!("Storage icon missing"))?;
        assert_eq!(hit.name, "Storage account");
        let folder = tempfile::tempdir()?;
        let store = CanvasStore::new(folder.path().to_owned());
        let doc = store.create("Icons".into(), None, CanvasScene::blank()?)?;
        let image = CanvasIcon::prepare(&store.assets(), &hit.key)?;
        let placed = image.insert(&store, &doc, None, None, None)?;
        let item = placed.document.selected().unwrap();
        assert_eq!(item.kind, CanvasElementKind::Image);
        let json = placed.document.scene().excalidraw_json(&store.assets())?;
        let exported = CanvasScene::import_excalidraw(&json, &store.assets())?;
        let source = exported.asset(item.file_id.as_ref().unwrap()).unwrap();
        assert!(source.is_svg());
        assert_eq!(
            store.assets().read(source.digest().unwrap())?,
            CanvasIcon::svg(&hit.key)?.as_bytes()
        );
        for icon in CanvasIcon::search("")? {
            let raster = CanvasRaster::svg(CanvasIcon::svg(&icon.key)?.as_bytes(), 64)?;
            assert!(
                raster.bytes().as_chunks::<4>().0.iter().any(|px| px[3] > 0),
                "Empty icon {}",
                icon.key
            );
        }
        Ok(())
    }
}
