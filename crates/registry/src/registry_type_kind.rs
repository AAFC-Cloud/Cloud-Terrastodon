use facet::Def;
use facet::Facet;
use facet::Shape;
use facet::Type;
use facet::UserType;

/// Structural form displayed in the linked type inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum RegistryTypeKind {
    Struct,
    Enum,
    Sequence,
    Map,
    Set,
    Option,
    Result,
    Pointer,
    Scalar,
    Opaque,
}

impl RegistryTypeKind {
    pub fn of(shape: &'static Shape) -> Self {
        match shape.def {
            Def::Array(_) | Def::List(_) | Def::Slice(_) | Def::NdArray(_) => Self::Sequence,
            Def::Set(_) => Self::Set,
            Def::Map(_) => Self::Map,
            Def::Option(_) => Self::Option,
            Def::Result(_) => Self::Result,
            Def::Pointer(_) => Self::Pointer,
            _ => match shape.ty {
                Type::User(UserType::Struct(_)) => Self::Struct,
                Type::User(UserType::Enum(_)) => Self::Enum,
                Type::Primitive(_) => Self::Scalar,
                _ => Self::Opaque,
            },
        }
    }
}
