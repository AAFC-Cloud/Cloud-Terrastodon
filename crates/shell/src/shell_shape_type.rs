use crate::shell_shape_member::ShellShapeMember;
use eyre::Result;
use facet::Def;
use facet::Facet;
use facet::Shape;
use facet::Type;
use facet::UserType;
use std::collections::HashMap;
use std::collections::VecDeque;
use teamy_cancellation::CancellationScope;

/// Type information from Facet's static schema, with no runtime field values.
#[derive(Facet)]
pub struct ShellShapeType {
    pub type_name: String,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub members: Vec<ShellShapeMember>,
}

cloud_terrastodon_registry::register_thing!(ShellShapeType);

#[cfg(test)]
mod tests {
    use super::*;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn describes_empty_lists_by_type_and_hides_sensitive_fields() -> Result<()> {
        #[derive(Facet)]
        struct Row {
            #[facet(rename = "displayName")]
            name: String,
            #[facet(sensitive)]
            secret: String,
        }

        CancellationToken::new().with_scope(|scope| {
            let sequence = <Vec<Row>>::SHAPE;
            let shallow = ShellShapeType::describe(sequence, 1, &scope)?;
            assert_eq!(shallow.len(), 1);
            assert_eq!(shallow[0].members[0].name, "item");
            assert!(shallow[0].members[0].described_type(&shallow).is_none());
            let expanded = ShellShapeType::describe(sequence, 2, &scope)?;
            assert_eq!(expanded.len(), 2);
            let element = expanded[0].members[0].described_type(&expanded).unwrap();
            let [visible] = element.members.as_slice() else {
                panic!("expected only the visible field");
            };
            assert_eq!(visible.name, "displayName");
            assert_eq!(visible.type_name, String::SHAPE.type_name().to_string());
            Ok(())
        })
    }

    #[test]
    fn expandable_members_link_to_distinct_shapes_with_the_same_display_name() -> Result<()> {
        mod first {
            #[derive(facet::Facet)]
            pub(super) struct SharedName {
                pub alpha: String,
            }
        }

        mod second {
            #[derive(facet::Facet)]
            pub(super) struct SharedName {
                pub beta: bool,
            }
        }

        #[derive(Facet)]
        struct Pair {
            first: first::SharedName,
            second: second::SharedName,
        }

        CancellationToken::new().with_scope(|scope| {
            let types = ShellShapeType::describe(Pair::SHAPE, 2, &scope)?;
            let [first, second] = types[0].members.as_slice() else {
                panic!("expected both fields of Pair");
            };
            assert_eq!(first.type_name, second.type_name);
            assert_eq!(
                first.described_type(&types).unwrap().members[0].name,
                "alpha"
            );
            assert_eq!(
                second.described_type(&types).unwrap().members[0].name,
                "beta"
            );
            assert_eq!(
                facet_json::to_string(first)?,
                r#"{"name":"first","type_name":"SharedName"}"#
            );
            Ok(())
        })
    }
}

impl ShellShapeType {
    /// Describe the static type and its member types to the requested depth.
    pub fn describe(
        root: &'static Shape,
        depth: usize,
        scope: &CancellationScope,
    ) -> Result<Vec<Self>> {
        let mut types = Vec::new();
        Self::append_descriptions(&mut types, [root], depth, scope)?;
        Ok(types)
    }

    fn append_descriptions(
        types: &mut Vec<Self>,
        roots: impl IntoIterator<Item = &'static Shape>,
        depth: usize,
        scope: &CancellationScope,
    ) -> Result<HashMap<&'static Shape, usize>> {
        let first = types.len();
        let mut indices = HashMap::new();
        let mut pending = VecDeque::new();
        for shape in roots {
            scope.bail_if_cancelled()?;
            let next_index = first + indices.len();
            indices.entry(shape).or_insert_with(|| {
                pending.push_back((shape, 0));
                next_index
            });
        }
        // Breadth-first traversal explains each type once at its closest use.
        // This also keeps recursive types and shared subgraphs bounded.
        while let Some((shape, level)) = pending.pop_front() {
            scope.bail_if_cancelled()?;
            let members = if level < depth {
                Self::members(shape)
                    .into_iter()
                    .map(|(name, child)| {
                        let described_type_index = (level + 1 < depth).then(|| {
                            let next_index = first + indices.len();
                            *indices.entry(child).or_insert_with(|| {
                                pending.push_back((child, level + 1));
                                next_index
                            })
                        });
                        ShellShapeMember::new(
                            name,
                            child.type_name().to_string(),
                            described_type_index,
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
            types.push(Self {
                type_name: shape.type_name().to_string(),
                members,
            });
        }
        Ok(indices)
    }

    pub(crate) fn describe_list(
        item: &'static Shape,
        depth: usize,
        scope: &CancellationScope,
    ) -> Result<Vec<Self>> {
        let mut types = vec![Self::list(item.type_name().to_string(), depth)];
        if depth > 1 {
            Self::append_descriptions(&mut types, [item], depth - 1, scope)?;
        }
        Ok(types)
    }

    pub(crate) fn describe_projection(
        fields: Vec<(String, &'static Shape)>,
        list: bool,
        depth: usize,
        scope: &CancellationScope,
    ) -> Result<Vec<Self>> {
        const RECORD_NAME: &str = "Record";
        let mut types = Vec::new();
        let depth = if list {
            types.push(Self::list(RECORD_NAME.to_owned(), depth));
            if depth <= 1 {
                return Ok(types);
            }
            depth - 1
        } else {
            depth
        };

        let record_index = types.len();
        types.push(Self {
            type_name: RECORD_NAME.to_owned(),
            members: Vec::new(),
        });
        let indices = if depth > 1 {
            Self::append_descriptions(
                &mut types,
                fields.iter().map(|(_, child)| *child),
                depth - 1,
                scope,
            )?
        } else {
            HashMap::new()
        };
        if depth > 0 {
            for (name, child) in fields {
                scope.bail_if_cancelled()?;
                types[record_index].members.push(ShellShapeMember::new(
                    name,
                    child.type_name().to_string(),
                    indices.get(child).copied(),
                ));
            }
        }
        Ok(types)
    }

    fn list(item_name: String, depth: usize) -> Self {
        Self {
            type_name: format!("Vec<{item_name}>"),
            members: if depth == 0 {
                Vec::new()
            } else {
                vec![ShellShapeMember::new(
                    "item".to_owned(),
                    item_name,
                    (depth > 1).then_some(1),
                )]
            },
        }
    }

    fn members(shape: &'static Shape) -> Vec<(String, &'static Shape)> {
        match shape.def {
            Def::Array(array) => return vec![("item".to_owned(), array.t())],
            Def::List(list) => return vec![("item".to_owned(), list.t())],
            Def::Slice(slice) => return vec![("item".to_owned(), slice.t())],
            Def::Set(set) => return vec![("item".to_owned(), set.t())],
            Def::Map(map) => {
                return vec![("key".to_owned(), map.k()), ("value".to_owned(), map.v())];
            }
            Def::Option(option) => return vec![("Some".to_owned(), option.t())],
            Def::Pointer(pointer) => {
                return pointer
                    .pointee()
                    .map(|inner| ("pointee".to_owned(), inner))
                    .into_iter()
                    .collect();
            }
            _ => {}
        }
        match shape.ty {
            Type::User(UserType::Struct(record)) => record
                .fields
                .iter()
                .filter(|field| {
                    !field.is_sensitive() && !field.should_skip_serializing_unconditional()
                })
                .map(|field| (field.effective_name().to_owned(), field.shape()))
                .collect(),
            Type::User(UserType::Enum(enumeration)) => enumeration
                .variants
                .iter()
                .flat_map(|variant| {
                    variant.data.fields.iter().filter_map(move |field| {
                        if field.is_sensitive() || field.should_skip_serializing_unconditional() {
                            return None;
                        }
                        Some((
                            format!("{}.{}", variant.effective_name(), field.effective_name()),
                            field.shape(),
                        ))
                    })
                })
                .collect(),
            _ => Vec::new(),
        }
    }
}
