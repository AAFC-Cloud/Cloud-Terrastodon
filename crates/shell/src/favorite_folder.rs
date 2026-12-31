use crate::FavoriteItemId;
use facet::Facet;

/// Children share an order across both folders and saved locations.
#[derive(Debug, Clone, Facet, Eq, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct FavoriteFolder {
    pub name: String,
    pub children: Vec<FavoriteItemId>,
}
