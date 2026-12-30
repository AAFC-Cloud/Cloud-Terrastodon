use crate::RegisteredCliLeaf;
use cloud_terrastodon_registry::RegisteredOperation;
use cloud_terrastodon_registry::RegisteredShape;
use facet::ConstTypeId;
use facet::Def;
use facet::Facet;
use facet::Shape;
use facet::StructKind;
use facet::Type;
use facet::UserType;
use std::collections::HashSet;

/// Resolve a command argument shape to its declared output shape for Figue `--shape`.
///
/// Unit outputs (`()`) are omitted so commands without structured output report
/// that they do not declare an output shape.
#[must_use]
pub fn resolve_command_output_shape(command_shape: &'static Shape) -> Option<&'static Shape> {
    let output_shape = if let Ok(Some(operation)) = RegisteredOperation::for_shape(command_shape) {
        Some(operation.output_shape())
    } else {
        RegisteredCliLeaf::agent_review_for_shape(command_shape)
            .ok()
            .flatten()
            .and_then(|review| review.output_shape)
    }?;
    (!output_shape.is_shape(<()>::SHAPE)).then_some(output_shape)
}

/// Enumerate deduplicated named domain shapes from the linked registry for
/// Figue's top-level `shape list` and `shape show <NAME>` commands.
#[must_use]
pub fn registered_domain_shapes() -> Vec<figue::ShapeEntry> {
    let mut seen = HashSet::new();
    let mut entries = Vec::new();

    for &registered in RegisteredShape::linked() {
        push_named_shape(
            registered.shape(),
            Some(registered),
            &mut seen,
            &mut entries,
        );
    }

    let mut wrapper_seen = HashSet::new();
    for output_shape in RegisteredCliLeaf::agent_review_output_shapes() {
        collect_named_shapes_from_container(
            output_shape,
            &mut wrapper_seen,
            &mut seen,
            &mut entries,
        );
    }

    entries
}

fn push_named_shape(
    shape: &'static Shape,
    registered: Option<RegisteredShape>,
    seen: &mut HashSet<ConstTypeId>,
    entries: &mut Vec<figue::ShapeEntry>,
) {
    if !is_named_domain_shape(shape) || !seen.insert(shape.id) {
        return;
    }
    let mut entry = figue::ShapeEntry::new(shape);
    let registered = registered.unwrap_or_else(|| RegisteredShape::from_shape(shape));
    let qualified = registered.qualified_name();
    if !qualified.is_empty() {
        entry = entry.with_qualified_name(qualified);
    }
    entries.push(entry);
}

fn collect_named_shapes_from_container(
    shape: &'static Shape,
    wrapper_seen: &mut HashSet<&'static Shape>,
    seen: &mut HashSet<ConstTypeId>,
    entries: &mut Vec<figue::ShapeEntry>,
) {
    if !wrapper_seen.insert(shape) {
        return;
    }
    match shape.def {
        Def::List(list) => {
            collect_named_shapes_from_container(list.t(), wrapper_seen, seen, entries);
        }
        Def::Set(set) => {
            collect_named_shapes_from_container(set.t(), wrapper_seen, seen, entries);
        }
        Def::Array(array) => {
            collect_named_shapes_from_container(array.t(), wrapper_seen, seen, entries);
        }
        Def::Slice(slice) => {
            collect_named_shapes_from_container(slice.t(), wrapper_seen, seen, entries);
        }
        Def::NdArray(array) => {
            collect_named_shapes_from_container(array.t(), wrapper_seen, seen, entries);
        }
        Def::Option(option) => {
            collect_named_shapes_from_container(option.t(), wrapper_seen, seen, entries);
        }
        Def::Map(map) => {
            collect_named_shapes_from_container(map.k(), wrapper_seen, seen, entries);
            collect_named_shapes_from_container(map.v(), wrapper_seen, seen, entries);
        }
        Def::Result(result) => {
            collect_named_shapes_from_container(result.t(), wrapper_seen, seen, entries);
            collect_named_shapes_from_container(result.e(), wrapper_seen, seen, entries);
        }
        Def::Pointer(pointer) => {
            if let Some(pointee) = pointer.pointee() {
                collect_named_shapes_from_container(pointee, wrapper_seen, seen, entries);
            }
        }
        _ => match shape.ty {
            Type::User(UserType::Struct(record)) if record.kind == StructKind::Tuple => {
                for field in record.fields {
                    collect_named_shapes_from_container(field.shape(), wrapper_seen, seen, entries);
                }
            }
            _ => push_named_shape(shape, None, seen, entries),
        },
    }
}

fn is_named_domain_shape(shape: &'static Shape) -> bool {
    if !matches!(shape.def, Def::Undefined) && shape.proxy.is_none() {
        return false;
    }
    match shape.ty {
        Type::User(UserType::Struct(record)) => record.kind != StructKind::Tuple,
        Type::User(UserType::Enum(_)) => true,
        _ => false,
    }
}
