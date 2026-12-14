use facet::Facet;

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct InventoryRow {
    pub key: String,
    pub id: String,
    pub provider: String,
    pub version: String,
    pub added_on: jiff::Timestamp,
    pub origin: String,
    pub present: bool,
    pub permitted: bool,
    pub selected: bool,
    pub active: bool,
    pub issue: Option<String>,
}
