/// The inventory displayed in a subscription's Overview.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum SubscriptionInventorySection {
    #[default]
    Resources,
    ResourceGroups,
}

impl SubscriptionInventorySection {
    pub const ALL: [Self; 2] = [Self::ResourceGroups, Self::Resources];

    pub fn label(self) -> &'static str {
        match self {
            Self::Resources => "Resources",
            Self::ResourceGroups => "Resource groups",
        }
    }
}
