use arbitrary::Arbitrary;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_registry::RegistryCatalogue;
use eyre::Result;
use facet::Facet;

/// List reflected types, registration sites and counts of incoming references.
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct RegistryTypeListArgs {
    /// Include only Things with value registrations, including automatic collection forms.
    #[facet(figue::named, default)]
    pub things_only: bool,
    /// Hide single-payload containers such as Vec, Arc and Option.
    #[facet(figue::named, default)]
    pub hide_wrappers: bool,
}

impl RegistryTypeListArgs {
    pub fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        let catalogue = RegistryCatalogue::linked()?;
        scope.bail_if_cancelled()?;
        let rows = if self.things_only {
            &catalogue.things
        } else {
            &catalogue.types
        };
        Ok(CliOutput::facet(
            rows.iter()
                .filter(|row| !self.hide_wrappers || row.shape.wrapped_type().is_none())
                .cloned()
                .collect::<Vec<_>>(),
        ))
    }
}

cloud_terrastodon_registry::register_thing!(RegistryTypeListArgs);
cloud_terrastodon_registry::register_arbitrary!(RegistryTypeListArgs);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_registry::RegistryTypeEntry;
    use std::collections::BTreeMap;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[derive(Facet)]
    struct Record<T> {
        value: T,
    }

    #[derive(Facet)]
    struct Inventory {
        items: Option<Arc<Vec<Record<u32>>>>,
        results: BTreeMap<String, Result<Record<u32>, u16>>,
    }
    cloud_terrastodon_registry::register_thing!(Inventory);

    #[tokio::test]
    async fn hiding_containers_preserves_records_and_multi_payload_types() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                for things_only in [false, true] {
                    let output = RegistryTypeListArgs {
                        things_only,
                        hide_wrappers: true,
                    }
                    .invoke(&scope)?;
                    let rows = output
                        .peek_facet()
                        .unwrap()
                        .get::<Vec<RegistryTypeEntry>>()?;
                    let has = |shape| rows.iter().any(|row| row.shape.shape() == shape);
                    assert!(has(Inventory::SHAPE));
                    assert!(!has(<Vec<Inventory>>::SHAPE));
                    assert!(!has(<Option<Arc<Vec<Record<u32>>>>>::SHAPE));
                    assert!(!has(<Arc<Vec<Record<u32>>>>::SHAPE));
                    assert!(!has(<Vec<Record<u32>>>::SHAPE));
                    assert_eq!(has(<Record<u32>>::SHAPE), !things_only);
                    assert_eq!(has(<Result<Record<u32>, u16>>::SHAPE), !things_only);
                    assert_eq!(
                        has(<BTreeMap<String, Result<Record<u32>, u16>>>::SHAPE),
                        !things_only
                    );
                }
                eyre::Ok(())
            })
            .await
    }
}
