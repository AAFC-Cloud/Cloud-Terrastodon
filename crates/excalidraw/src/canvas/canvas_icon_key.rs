use super::CanvasIcon;
use super::CanvasImageMime;
use cloud_terrastodon_iconography::NavigationIcon;
use cloud_terrastodon_iconography::registered_svg_functions;
use cloud_terrastodon_iconography_azure as _;
use cloud_terrastodon_iconography_azure_devops as _;
use cloud_terrastodon_registry::ArbitraryBytes;
use cloud_terrastodon_registry::FunctionTraitContract;
use cloud_terrastodon_registry::explicit_arbitrary_registrations;
use eyre::Report;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;
use std::sync::OnceLock;

/// Exact identifier of an insertable registry or navigation icon. The catalog
/// supplies the only valid keys, including during Facet deserialization.
#[derive(Clone, Copy, Debug, Eq, Facet, Hash, Ord, PartialEq, PartialOrd)]
#[facet(proxy = String)]
pub struct CanvasIconKey(&'static str);

type Catalog = BTreeMap<&'static str, (CanvasIcon, CanvasImageMime, Cow<'static, [u8]>)>;

impl CanvasIconKey {
    fn linked() -> Result<Catalog> {
        let mut entries = Catalog::new();
        for artwork in NavigationIcon::ALL {
            let icon = CanvasIcon {
                key: Self(artwork.key),
                name: artwork.name.into(),
                category: artwork.area.into(),
            };
            let mime = if artwork.uri.ends_with(".png") {
                CanvasImageMime::Png
            } else {
                CanvasImageMime::Svg
            };
            ensure!(
                entries
                    .insert(artwork.key, (icon, mime, Cow::Borrowed(artwork.bytes)))
                    .is_none(),
                "Ambiguous icon key {}",
                artwork.key
            );
        }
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
            let key = shape.type_identifier;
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
                    .map_err(|_| eyre!("Invalid {contract} projection for {key}"))?)
            };
            let icon = CanvasIcon {
                key: Self(key),
                name: project("SvgIcon::name")?.into_owned(),
                category: project("SvgIcon::category")?.into_owned(),
            };
            let bytes = match project("SvgIcon::svg")? {
                Cow::Borrowed(svg) => Cow::Borrowed(svg.as_bytes()),
                Cow::Owned(svg) => Cow::Owned(svg.into_bytes()),
            };
            ensure!(
                entries
                    .insert(key, (icon, CanvasImageMime::Svg, bytes))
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

    pub(super) fn icons() -> Result<impl Iterator<Item = &'static CanvasIcon>> {
        Ok(Self::catalog()?.values().map(|(icon, ..)| icon))
    }

    pub fn artwork(self) -> Result<(CanvasImageMime, &'static [u8])> {
        Self::catalog()?
            .get(self.0)
            .map(|(_, mime, bytes)| (*mime, bytes.as_ref()))
            .ok_or_else(|| eyre!("Missing registered artwork for {self}"))
    }

    pub fn svg(self) -> Result<&'static str> {
        let (mime, bytes) = self.artwork()?;
        ensure!(mime == CanvasImageMime::Svg, "{self} is a raster icon");
        Ok(std::str::from_utf8(bytes)?)
    }
}

impl fmt::Display for CanvasIconKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl FromStr for CanvasIconKey {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        Self::catalog()?
            .get(value)
            .map(|(icon, ..)| icon.key)
            .ok_or_else(|| {
                eyre!("Unknown canvas icon {value}. Use excalidraw icons to find its key.")
            })
    }
}

impl TryFrom<String> for CanvasIconKey {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&CanvasIconKey> for String {
    fn from(value: &CanvasIconKey) -> Self {
        value.to_string()
    }
}

cloud_terrastodon_registry::register_thing!(CanvasIconKey);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exact_registered_keys_survive_the_wire_boundary() -> Result<()> {
        let encoded = r#""AzureStorageAccountIcon""#;
        let key: CanvasIconKey = facet_json::from_str(encoded)?;
        assert_eq!(facet_json::to_string(&key)?, encoded);
        assert!(!key.svg()?.is_empty());
        for query in [
            "",
            "strg acct",
            "MissingSyntheticIcon",
            "azurestorageaccounticon",
        ] {
            assert!(query.parse::<CanvasIconKey>().is_err());
            assert!(
                facet_json::from_str::<CanvasIconKey>(&facet_json::to_string(&query)?).is_err()
            );
        }
        Ok(())
    }
}
