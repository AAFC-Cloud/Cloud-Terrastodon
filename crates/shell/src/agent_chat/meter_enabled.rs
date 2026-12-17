use facet::Facet;
/// Explicit switch value so both --enabled true and --enabled false consume a value.
#[derive(Debug, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum MeterEnabled {
    True,
    False,
}
cloud_terrastodon_registry::register_thing!(MeterEnabled);
