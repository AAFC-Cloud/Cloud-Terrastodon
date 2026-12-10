use crate::shell_shape_member::ShellShapeMember;
use eyre::Result;
use facet::Def;
use facet::Facet;
use facet::Shape;
use facet::Type;
use facet::UserType;
use std::collections::HashMap;
use std::collections::HashSet;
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

    #[test]
    fn unwraps_arc_and_other_transparent_pointers_without_pointee_hops() -> Result<()> {
        use std::borrow::Cow;
        use std::collections::BTreeMap;
        use std::rc::Rc;
        use std::sync::Arc;

        #[derive(Clone, Facet)]
        struct Leaf {
            label: String,
        }

        #[derive(Facet)]
        struct Record {
            shared: Arc<Leaf>,
            boxed: Box<Leaf>,
            counted: Rc<Leaf>,
            borrowed: Cow<'static, Leaf>,
            optional: Option<Arc<Leaf>>,
            grouped: BTreeMap<String, Vec<Arc<Leaf>>>,
        }

        CancellationToken::new().with_scope(|scope| {
            // Default depth 2 on Vec<Arc<Record>> exposes Record's fields directly.
            let list = ShellShapeType::describe(<Vec<Arc<Record>>>::SHAPE, 2, &scope)?;
            assert_eq!(list.len(), 2);
            assert_eq!(list[0].type_name, "Vec<Record>");
            assert_eq!(list[0].members.len(), 1);
            assert_eq!(list[0].members[0].name, "item");
            assert_eq!(list[0].members[0].type_name, "Record");
            let record = list[0].members[0].described_type(&list).unwrap();
            assert_eq!(record.type_name, "Record");
            assert!(
                record
                    .members
                    .iter()
                    .all(|member| member.name != "pointee" && !member.type_name.contains("Arc<"))
            );
            let member_type = |name: &str| {
                record
                    .members
                    .iter()
                    .find(|member| member.name == name)
                    .map(|member| member.type_name.as_str())
            };
            assert_eq!(member_type("shared"), Some("Leaf"));
            assert_eq!(member_type("boxed"), Some("Leaf"));
            assert_eq!(member_type("counted"), Some("Leaf"));
            assert_eq!(member_type("borrowed"), Some("Leaf"));
            assert_eq!(member_type("optional"), Some("Option<Leaf>"));
            assert_eq!(member_type("grouped"), Some("BTreeMap<String, Vec<Leaf>>"));

            // Root Arc<Record> unwraps immediately at depth 1 and deduplicates with Record.
            let root_arc = ShellShapeType::describe(<Arc<Record>>::SHAPE, 1, &scope)?;
            assert_eq!(root_arc.len(), 1);
            assert_eq!(root_arc[0].type_name, "Record");
            assert!(root_arc[0].members.iter().any(|m| m.name == "shared"));

            // Depth 3 on Vec<Arc<Record>> reaches Leaf's fields without wasting a hop on Arc.
            let deep = ShellShapeType::describe(<Vec<Arc<Record>>>::SHAPE, 3, &scope)?;
            let deep_record = deep[0].members[0].described_type(&deep).unwrap();
            let shared_member = deep_record
                .members
                .iter()
                .find(|member| member.name == "shared")
                .unwrap();
            let leaf = shared_member.described_type(&deep).unwrap();
            assert_eq!(leaf.type_name, "Leaf");
            assert_eq!(leaf.members.len(), 1);
            assert_eq!(leaf.members[0].name, "label");

            // List and projection helpers also unwrap transparent pointer items and fields.
            let described_list = ShellShapeType::describe_list(<Arc<Leaf>>::SHAPE, 2, &scope)?;
            assert_eq!(described_list[0].type_name, "Vec<Leaf>");
            assert_eq!(described_list[0].members[0].type_name, "Leaf");
            assert_eq!(
                described_list[0].members[0]
                    .described_type(&described_list)
                    .unwrap()
                    .members[0]
                    .name,
                "label"
            );

            let projected = ShellShapeType::describe_projection(
                vec![("leaf".to_owned(), <Arc<Leaf>>::SHAPE)],
                false,
                2,
                &scope,
            )?;
            assert_eq!(projected[0].members[0].type_name, "Leaf");
            assert_eq!(
                projected[0].members[0]
                    .described_type(&projected)
                    .unwrap()
                    .members[0]
                    .name,
                "label"
            );
            eyre::Ok(())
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
            let shape = Self::unwrap_transparent_pointers(shape);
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
                        let child = Self::unwrap_transparent_pointers(child);
                        let described_type_index = (level + 1 < depth).then(|| {
                            let next_index = first + indices.len();
                            *indices.entry(child).or_insert_with(|| {
                                pending.push_back((child, level + 1));
                                next_index
                            })
                        });
                        ShellShapeMember::new(
                            name,
                            Self::display_type_name(child),
                            described_type_index,
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
            types.push(Self {
                type_name: Self::display_type_name(shape),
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
        let item = Self::unwrap_transparent_pointers(item);
        let mut types = vec![Self::list(Self::display_type_name(item), depth)];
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

        let unwrapped_fields: Vec<_> = fields
            .into_iter()
            .map(|(name, child)| (name, Self::unwrap_transparent_pointers(child)))
            .collect();
        let record_index = types.len();
        types.push(Self {
            type_name: RECORD_NAME.to_owned(),
            members: Vec::new(),
        });
        let indices = if depth > 1 {
            Self::append_descriptions(
                &mut types,
                unwrapped_fields.iter().map(|(_, child)| *child),
                depth - 1,
                scope,
            )?
        } else {
            HashMap::new()
        };
        if depth > 0 {
            for (name, child) in unwrapped_fields {
                scope.bail_if_cancelled()?;
                types[record_index].members.push(ShellShapeMember::new(
                    name,
                    Self::display_type_name(child),
                    indices.get(child).copied(),
                ));
            }
        }
        Ok(types)
    }

    /// Unwrap borrowable smart-pointer wrappers (`Arc`, `Rc`, `Box`, `Cow`, `&T`)
    /// that are transparent in JSON and shell projections.
    pub(crate) fn unwrap_transparent_pointers(mut shape: &'static Shape) -> &'static Shape {
        let mut visited = HashSet::new();
        while visited.insert(shape) {
            let Def::Pointer(pointer) = shape.def else {
                break;
            };
            if pointer.vtable.borrow_fn.is_none() {
                break;
            }
            let Some(pointee) = pointer.pointee() else {
                break;
            };
            shape = pointee;
        }
        shape
    }

    /// Render a concise type name with transparent pointer wrappers removed
    /// from the root and nested standard containers.
    pub(crate) fn display_type_name(shape: &'static Shape) -> String {
        let mut visited = HashSet::new();
        Self::display_type_name_inner(shape, &mut visited)
    }

    fn display_type_name_inner(
        shape: &'static Shape,
        visited: &mut HashSet<&'static Shape>,
    ) -> String {
        let shape = Self::unwrap_transparent_pointers(shape);
        if !visited.insert(shape) {
            return shape.type_name().to_string();
        }
        let rendered = match shape.def {
            Def::List(list) if !shape.type_params.is_empty() => format!(
                "{}<{}>",
                shape.type_identifier,
                Self::display_type_name_inner(list.t(), visited),
            ),
            Def::Set(set) if !shape.type_params.is_empty() => format!(
                "{}<{}>",
                shape.type_identifier,
                Self::display_type_name_inner(set.t(), visited),
            ),
            Def::Option(option) if !shape.type_params.is_empty() => format!(
                "{}<{}>",
                shape.type_identifier,
                Self::display_type_name_inner(option.t(), visited),
            ),
            Def::Map(map) if !shape.type_params.is_empty() => format!(
                "{}<{}, {}>",
                shape.type_identifier,
                Self::display_type_name_inner(map.k(), visited),
                Self::display_type_name_inner(map.v(), visited),
            ),
            Def::Result(result) if !shape.type_params.is_empty() => format!(
                "{}<{}, {}>",
                shape.type_identifier,
                Self::display_type_name_inner(result.t(), visited),
                Self::display_type_name_inner(result.e(), visited),
            ),
            Def::Array(array) => format!(
                "[{}; {}]",
                Self::display_type_name_inner(array.t(), visited),
                array.n,
            ),
            Def::Slice(slice) => format!(
                "[{}]",
                Self::display_type_name_inner(slice.t(), visited),
            ),
            _ => shape.type_name().to_string(),
        };
        visited.remove(shape);
        rendered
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
