use arbitrary::Arbitrary;
use facet::Facet;

/// How a user was created, from
/// [Microsoft Graph v1.0 `user.creationType`](https://learn.microsoft.com/en-us/graph/api/resources/user?view=graph-rest-1.0#properties).
/// Regular work and school accounts use a null property.
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(proxy = String)]
#[repr(C)]
pub enum EntraUserCreationType {
    Invitation,
    LocalAccount,
    EmailVerified,
    SelfServiceSignUp,
    #[arbitrary(skip)]
    Unknown(String),
}

impl From<String> for EntraUserCreationType {
    fn from(value: String) -> Self {
        match value.as_str() {
            "Invitation" => Self::Invitation,
            "LocalAccount" => Self::LocalAccount,
            "EmailVerified" => Self::EmailVerified,
            "SelfServiceSignUp" => Self::SelfServiceSignUp,
            _ => {
                #[cfg(debug_assertions)]
                unreachable!("Unknown {} value: {value:?}", std::any::type_name::<Self>());
                #[cfg(not(debug_assertions))]
                Self::Unknown(value)
            }
        }
    }
}

impl From<&EntraUserCreationType> for String {
    fn from(value: &EntraUserCreationType) -> Self {
        match value {
            EntraUserCreationType::Invitation => "Invitation",
            EntraUserCreationType::LocalAccount => "LocalAccount",
            EntraUserCreationType::EmailVerified => "EmailVerified",
            EntraUserCreationType::SelfServiceSignUp => "SelfServiceSignUp",
            EntraUserCreationType::Unknown(value) => value,
        }
        .to_owned()
    }
}

cloud_terrastodon_registry::register_thing!(EntraUserCreationType);
cloud_terrastodon_registry::register_arbitrary!(EntraUserCreationType);
