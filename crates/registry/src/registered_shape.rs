use crate::AGENT_COMMAND_REGISTRATIONS;
use crate::CONTRACT_REGISTRATION_POINTS;
use crate::FunctionDescriptor;
use crate::RegisteredOperation;
use crate::RegisteredShapeIndex;
use crate::Thing;
use crate::describe_shape;
use facet::Def;
use facet::Facet;
use facet::Shape;
use facet::Type;
use facet::UserType;
use std::collections::HashSet;
use std::fmt;
use std::str::FromStr;
use std::sync::LazyLock;

/// A typed reference to a Facet shape available to discovery planning.
///
/// This is type metadata, never a fabricated instance of the referenced type.
/// Its string representation includes the defining module when available;
/// parsing also accepts an unambiguous short display name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Facet)]
#[facet(proxy = String)]
pub struct RegisteredShape(#[facet(opaque)] &'static Shape);

impl RegisteredShape {
    /// Facet shapes reachable from the linked registry, in display-name order.
    pub fn linked() -> &'static [Self] {
        static SHAPES: LazyLock<Vec<RegisteredShape>> = LazyLock::new(|| {
            let mut roots = crate::known_things()
                .into_iter()
                .map(|thing| thing.shape)
                .collect::<Vec<_>>();
            for function in crate::known_function_descriptors() {
                roots.extend([function.input_shape, function.output_shape]);
            }
            for registration in CONTRACT_REGISTRATION_POINTS.iter() {
                if let Some(operation) = registration.payload_ref::<RegisteredOperation>() {
                    roots.extend([operation.operation_shape(), operation.output_shape()]);
                }
            }
            for command in AGENT_COMMAND_REGISTRATIONS.iter() {
                roots.push(command.shape);
                roots.extend(command.output_shape);
            }
            RegisteredShape::reachable(roots)
        });
        &SHAPES
    }

    pub const fn from_shape(shape: &'static Shape) -> Self {
        Self(shape)
    }

    pub const fn shape(self) -> &'static Shape {
        self.0
    }

    /// The immediate payload of a single-type container, as followed by field links.
    /// Maps and results have two distinct roles, so both remain visible for inspection.
    pub fn wrapped_type(self) -> Option<Self> {
        Some(Self(match self.0.def {
            Def::List(list) => list.t(),
            Def::Set(set) => set.t(),
            Def::Array(array) => array.t(),
            Def::Slice(slice) => slice.t(),
            Def::NdArray(array) => array.t(),
            Def::Option(option) => option.t(),
            Def::Pointer(pointer) => pointer.pointee()?,
            _ => return None,
        }))
    }

    /// Include the modules of generic arguments as well. Two lists may have
    /// the same short label but contain unrelated types named `Item`.
    pub fn qualified_name(self) -> String {
        Self::linked_index().qualified_name(self)
    }

    fn linked_index() -> &'static RegisteredShapeIndex {
        static LINKED_SHAPES: LazyLock<RegisteredShapeIndex> =
            LazyLock::new(|| RegisteredShapeIndex::new(RegisteredShape::linked().iter().copied()));
        &LINKED_SHAPES
    }

    pub(crate) fn schema_name(self) -> String {
        fn name(shape: &'static Shape, stack: &mut Vec<&'static Shape>) -> String {
            let prefix = shape
                .module_path
                .map(|module| format!("{module}::"))
                .unwrap_or_default();
            // Facet exposes the integer through the transparent inner shape
            // of NonZero instead of a generic parameter.
            if shape.module_path.is_none()
                && shape.type_identifier == "NonZero"
                && let Some(integer) = shape.inner
            {
                return format!("NonZero<{}>", integer.type_name());
            }
            if (shape.type_params.is_empty() && shape.const_params.is_empty())
                || stack.contains(&shape)
            {
                return format!("{prefix}{}", shape.type_name());
            }
            stack.push(shape);
            let mut args = shape
                .type_params
                .iter()
                .map(|param| name(param.shape(), stack))
                .collect::<Vec<_>>();
            args.extend(
                shape
                    .const_params
                    .iter()
                    .map(|param| param.value.to_string()),
            );
            stack.pop();
            format!("{prefix}{}<{}>", shape.type_identifier, args.join(", "))
        }
        name(self.0, &mut Vec::new())
    }

    /// Collect the supplied registrations and their reflected descendants.
    /// Includes collection elements and request fields without invoking any
    /// registration, constructor, credential provider, or arbitrary generator.
    pub fn all(
        functions: impl IntoIterator<Item = &'static FunctionDescriptor>,
        things: impl IntoIterator<Item = &'static Thing>,
    ) -> Vec<Self> {
        let mut pending = things
            .into_iter()
            .map(|thing| thing.shape)
            .collect::<Vec<_>>();
        for function in functions {
            pending.extend([function.input_shape, function.output_shape]);
        }
        Self::reachable(pending)
    }

    fn reachable(mut pending: Vec<&'static Shape>) -> Vec<Self> {
        let mut seen = HashSet::new();
        while let Some(shape) = pending.pop() {
            if !seen.insert(shape) {
                continue;
            }
            if let Some(payload) = Self(shape).wrapped_type() {
                pending.push(payload.0);
                continue;
            }
            match shape.def {
                Def::Map(map) => pending.extend([map.k(), map.v()]),
                Def::Result(result) => pending.extend([result.t(), result.e()]),
                _ => match shape.ty {
                    Type::User(UserType::Struct(record)) => {
                        pending.extend(record.fields.iter().map(|field| field.shape()));
                    }
                    Type::User(UserType::Enum(enumeration)) => {
                        pending.extend(enumeration.variants.iter().flat_map(|variant| {
                            variant.data.fields.iter().map(|field| field.shape())
                        }));
                    }
                    _ => {}
                },
            }
        }
        let mut shapes = seen.into_iter().map(Self).collect::<Vec<_>>();
        shapes.sort_by_cached_key(ToString::to_string);
        shapes
    }
}

impl fmt::Display for RegisteredShape {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(module) = self.0.module_path {
            write!(formatter, "{module}::")?;
        }
        formatter.write_str(&describe_shape(self.0))
    }
}

impl FromStr for RegisteredShape {
    type Err = eyre::Report;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        // The user-facing parsing boundary opts into the linked catalog. The
        // planning algorithm and explicit resolution API remain catalog-driven.
        // Link-time registrations are immutable, so collect and index them only
        // once rather than traversing every shape for each parsed target name.
        Self::linked_index().resolve(name)
    }
}

impl TryFrom<String> for RegisteredShape {
    type Error = eyre::Report;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        name.parse()
    }
}

impl From<&RegisteredShape> for String {
    fn from(shape: &RegisteredShape) -> Self {
        shape.qualified_name()
    }
}

crate::register_thing!(RegisteredShape);

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Facet)]
    struct NestedOutput {
        items: Vec<Option<first::Item>>,
    }

    crate::register_thing!(NestedOutput);

    mod first {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Item;
    }

    #[test]
    fn catalog_exposes_nested_targets_without_requiring_each_child_to_register() {
        let output = crate::known_thing_for_shape(NestedOutput::SHAPE).unwrap();
        let index = RegisteredShapeIndex::new(RegisteredShape::all([], [output]));
        assert_eq!(index.resolve("Item").unwrap().shape(), first::Item::SHAPE);
        let value = crate::RuntimeValue::from_text(
            RegisteredShape::SHAPE,
            &RegisteredShape::from_shape(first::Item::SHAPE).to_string(),
        )
        .unwrap();
        let value = value
            .into_box::<RegisteredShape>()
            .unwrap()
            .downcast::<RegisteredShape>()
            .unwrap();
        assert_eq!(value.shape(), first::Item::SHAPE);
    }
}
