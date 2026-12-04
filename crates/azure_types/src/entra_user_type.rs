use arbitrary::Arbitrary;
use facet::Facet;

/// The account's relationship to the resource tenant, from
/// [Microsoft Graph v1.0 `user.userType`](https://learn.microsoft.com/en-us/graph/api/resources/user?view=graph-rest-1.0#properties).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(proxy = String)]
#[repr(C)]
pub enum EntraUserType {
    Member,
    Guest,
    #[arbitrary(skip)]
    Unknown(String),
}

impl From<String> for EntraUserType {
    fn from(value: String) -> Self {
        match value.as_str() {
            "Member" => Self::Member,
            "Guest" => Self::Guest,
            _ => {
                #[cfg(debug_assertions)]
                unreachable!("Unknown {} value: {value:?}", std::any::type_name::<Self>());
                #[cfg(not(debug_assertions))]
                Self::Unknown(value)
            }
        }
    }
}

impl From<&EntraUserType> for String {
    fn from(value: &EntraUserType) -> Self {
        match value {
            EntraUserType::Member => "Member",
            EntraUserType::Guest => "Guest",
            EntraUserType::Unknown(value) => value,
        }
        .to_owned()
    }
}

cloud_terrastodon_registry::register_thing!(EntraUserType);
cloud_terrastodon_registry::register_arbitrary!(EntraUserType);
