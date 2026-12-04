use arbitrary::Arbitrary;
use facet::Facet;

/// Type of a [Microsoft Graph application permission declaration](https://learn.microsoft.com/en-us/graph/api/resources/resourceaccess?view=graph-rest-1.0#properties).
#[derive(Arbitrary, Clone, Debug, Eq, Facet, PartialEq)]
#[facet(proxy = String)]
#[repr(C)]
pub enum EntraResourceAccessKind {
    /// An OAuth delegated permission scope.
    Scope,
    /// An application role requested by the application for itself.
    Role,
    #[arbitrary(skip)]
    Unknown(String),
}

impl EntraResourceAccessKind {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Scope => "Scope",
            Self::Role => "Role",
            Self::Unknown(value) => value,
        }
    }
}

impl From<String> for EntraResourceAccessKind {
    fn from(value: String) -> Self {
        match value.as_str() {
            "Scope" => Self::Scope,
            "Role" => Self::Role,
            _ => {
                #[cfg(debug_assertions)]
                unreachable!("Unknown {} value: {value:?}", std::any::type_name::<Self>());
                #[cfg(not(debug_assertions))]
                Self::Unknown(value)
            }
        }
    }
}

impl From<&EntraResourceAccessKind> for String {
    fn from(value: &EntraResourceAccessKind) -> Self {
        value.as_str().to_owned()
    }
}

cloud_terrastodon_registry::register_thing!(EntraResourceAccessKind);
cloud_terrastodon_registry::register_arbitrary!(EntraResourceAccessKind);
