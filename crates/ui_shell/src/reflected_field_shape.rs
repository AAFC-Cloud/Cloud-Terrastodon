use crate::reflected_value::ReflectedValue;
use facet::Def;
use facet::Shape;
use facet::Type;
use facet::UserType;

/// Logical type of a field materialized as a dynamic value. A projected
/// list can retain its item type without a concrete Rust collection type.
#[derive(Clone, Copy)]
pub enum ReflectedFieldShape {
    Value(&'static Shape),
    List(&'static Shape),
}

impl ReflectedFieldShape {
    pub(crate) fn display(self) -> Option<String> {
        match self {
            Self::Value(shape) if matches!(shape.def, Def::DynamicValue(_)) => None,
            Self::Value(shape) => Some(ReflectedValue::shape_type_name(shape)),
            Self::List(item) => Some(format!("Vec<{}>", ReflectedValue::shape_type_name(item))),
        }
    }

    pub(crate) fn child(self, name: &str) -> Option<Self> {
        let mut shape = match self {
            Self::List(item) => return Some(Self::Value(item)),
            Self::Value(shape) => shape,
        };
        loop {
            match shape.def {
                Def::Pointer(pointer) => shape = pointer.pointee?,
                Def::Option(option) => shape = option.t,
                Def::List(list) => return Some(Self::Value(list.t)),
                Def::Array(array) => return Some(Self::Value(array.t)),
                Def::Slice(slice) => return Some(Self::Value(slice.t)),
                Def::Map(map) => return Some(Self::Value(map.v)),
                _ => break,
            }
        }
        let Type::User(UserType::Struct(record)) = shape.ty else {
            return None;
        };
        record
            .fields
            .iter()
            .find(|field| field.effective_name() == name || field.name == name)
            .filter(|field| !field.is_sensitive() && !field.should_skip_serializing_unconditional())
            .map(|field| Self::Value(field.shape()))
    }
}
