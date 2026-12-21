use crate::RegisteredShape;
use facet::Def;
use facet::Facet;
use facet::Field;
use facet::Shape;
use facet::Type;
use facet::UserType;
use std::collections::HashSet;

/// Field, variant (including unit variants), or element of a reflected container.
/// The definition skips wrapper types for one-click navigation to the payload.
#[derive(Debug, Clone, Facet)]
pub struct RegistryTypeMember {
    pub name: String,
    pub wire_name: Option<String>,
    pub type_name: Option<String>,
    pub declared_type: Option<RegisteredShape>,
    pub definition: Option<RegisteredShape>,
    pub description: String,
}

impl RegistryTypeMember {
    fn new(name: &str, wire: &str, ty: Option<&'static Shape>, doc: &[&str]) -> Self {
        Self {
            name: name.to_owned(),
            wire_name: (wire != name).then(|| wire.to_owned()),
            type_name: ty.map(|s| s.type_name().to_string()),
            declared_type: ty.map(RegisteredShape::from_shape),
            definition: ty.map(Self::payload).map(RegisteredShape::from_shape),
            description: doc
                .iter()
                .map(|line| line.trim())
                .collect::<Vec<_>>()
                .join(" "),
        }
    }

    fn payload(mut shape: &'static Shape) -> &'static Shape {
        let mut seen = HashSet::new();
        while seen.insert(shape) {
            shape = match shape.def {
                Def::Array(array) => array.t(),
                Def::Slice(slice) => slice.t(),
                Def::Set(set) => set.t(),
                Def::List(list) => list.t(),
                Def::NdArray(array) => array.t(),
                Def::Option(option) => option.t(),
                Def::Pointer(pointer) => match pointer.pointee() {
                    Some(child) => child,
                    None => break,
                },
                _ => break,
            };
        }
        shape
    }

    fn field(prefix: &str, field: &Field) -> Self {
        Self::new(
            &format!("{prefix}{}", field.name),
            &format!("{prefix}{}", field.effective_name()),
            Some(field.shape()),
            field.doc,
        )
    }

    /// Collect metadata only. No defaults, user values, or credentials are read.
    pub fn of(shape: &'static Shape) -> Vec<Self> {
        let parameter = |name: &str, ty| Self::new(name, name, Some(ty), &[]);
        match shape.def {
            Def::List(list) => vec![parameter("item", list.t())],
            Def::Array(array) => vec![parameter("item", array.t())],
            Def::Slice(slice) => vec![parameter("item", slice.t())],
            Def::NdArray(array) => vec![parameter("item", array.t())],
            Def::Set(set) => vec![parameter("item", set.t())],
            Def::Map(map) => vec![parameter("key", map.k()), parameter("value", map.v())],
            Def::Pointer(pointer) => pointer
                .pointee()
                .map(|ty| parameter("pointee", ty))
                .into_iter()
                .collect(),
            Def::Option(option) => vec![
                parameter("Some", option.t()),
                Self::new("None", "None", None, &[]),
            ],
            Def::Result(result) => vec![parameter("Ok", result.t()), parameter("Err", result.e())],
            _ => match shape.ty {
                Type::User(UserType::Struct(record)) => record
                    .fields
                    .iter()
                    .map(|field| Self::field("", field))
                    .collect(),
                Type::User(UserType::Enum(enumeration)) => {
                    let mut members = Vec::new();
                    for variant in enumeration.variants {
                        members.push(Self::new(
                            variant.name,
                            variant.effective_name(),
                            None,
                            variant.doc,
                        ));
                        let prefix = format!("{}.", variant.name);
                        members.extend(
                            variant
                                .data
                                .fields
                                .iter()
                                .map(|field| Self::field(&prefix, field)),
                        );
                    }
                    members
                }
                _ => Vec::new(),
            },
        }
    }
}
