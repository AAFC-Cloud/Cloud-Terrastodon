use crate::SelectCommand;
use crate::ShellMappedEntry;
use crate::ShellShapeType;
use crate::shell_projection::ShellProjection;
use crate::shell_row_selection::ShellRowSelection;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::bail;
use facet::Def;
use facet::Facet;
use facet::ScalarType;
use facet::Shape;
use facet::Type;
use facet::UserType;
use facet_value::Value;
use std::collections::HashSet;
use std::fmt::Display;
use teamy_cancellation::CancellationScope;

/// The logical type flowing through a pipeline that is only inspecting a schema.
#[derive(Clone, Debug)]
pub enum ShellPipelineShape {
    Foreign(crate::foreign_shape::ForeignShape),
    Reflected {
        value: &'static Shape,
        pipeline_rows: Option<&'static Shape>,
    },
    /// The source type of a single field materialized as a dynamic Facet value.
    Serialized(&'static Shape),
    /// Collection operators describe the selected row type before the runtime
    /// pipeline materializes it as a dynamic Facet value.
    List(&'static Shape),
    /// A record composed from selected fields, optionally repeated for each row.
    Projection {
        fields: Vec<(String, &'static Shape)>,
        list: bool,
    },
}

impl ShellPipelineShape {
    pub fn reflected(value: &'static Shape) -> Self {
        Self::Reflected {
            value,
            pipeline_rows: None,
        }
    }

    /// Inspect the same shape a shell pipeline would see, without reading a live stream.
    pub fn from_output(output: &CliOutput) -> Option<Self> {
        if let Some(projection) = output.renderer::<ShellProjection>() {
            return Some(projection.shape.clone());
        }
        if let Some(selection) = output.renderer::<ShellRowSelection>() {
            return Some(Self::List(selection.item));
        }
        if let Some(stream) = crate::shell_stream::handle(output) {
            return stream.shape.clone();
        }
        Some(Self::Reflected {
            value: output.peek_facet()?.shape(),
            pipeline_rows: output.peek_facet_rows().map(|rows| rows.shape()),
        })
    }

    /// Return the source type when the pipeline result corresponds to a Facet type.
    pub(crate) fn source_shape(&self) -> Option<&'static Shape> {
        match self {
            Self::Reflected { value, .. } | Self::Serialized(value) => Some(*value),
            Self::Foreign(_) | Self::List(_) | Self::Projection { .. } => None,
        }
    }

    /// True when this pipeline shape describes mapped `{ key, value }` entries.
    #[must_use]
    pub fn is_mapped_entries(&self) -> bool {
        match self {
            Self::Reflected {
                value,
                pipeline_rows,
            } => Self::innermost(pipeline_rows.unwrap_or(*value))
                .and_then(Self::item)
                .and_then(Self::innermost)
                .is_some_and(|item| item.is_type::<ShellMappedEntry>()),
            Self::Serialized(value) => Self::innermost(value)
                .and_then(Self::item)
                .and_then(Self::innermost)
                .is_some_and(|item| item.is_type::<ShellMappedEntry>()),
            Self::List(item) => {
                Self::innermost(item).is_some_and(|item| item.is_type::<ShellMappedEntry>())
            }
            Self::Projection { fields, list: true } => {
                fields.len() == 2 && fields[0].0 == "key" && fields[1].0 == "value"
            }
            Self::Projection { list: false, .. } | Self::Foreign(_) => false,
        }
    }

    /// Return the Facet row [`Shape`] when this pipeline shape describes a reflected collection
    /// or single record whose columns can be derived statically.
    #[must_use]
    pub fn static_row_shape(&self) -> Option<&'static Shape> {
        match self {
            Self::List(item) => Some(*item),
            Self::Reflected {
                value,
                pipeline_rows,
            } => {
                let container = Self::innermost(pipeline_rows.unwrap_or(*value))?;
                Some(Self::item(container).unwrap_or(container))
            }
            Self::Serialized(value) => {
                let container = Self::innermost(value)?;
                Some(Self::item(container).unwrap_or(container))
            }
            Self::Foreign(_) | Self::Projection { .. } => None,
        }
    }

    /// The shape of the complete input, the current item, and whether it is a list.
    pub(crate) fn row_input(&self) -> Option<(Option<&'static Shape>, &'static Shape, bool)> {
        let value = match self {
            Self::Reflected {
                value,
                pipeline_rows,
            } => pipeline_rows.unwrap_or(*value),
            Self::Serialized(value) => *value,
            Self::List(item) => return Some((None, *item, true)),
            Self::Foreign(foreign) => return foreign.row_input(),
            Self::Projection { list: true, .. } => return Some((None, Value::SHAPE, true)),
            Self::Projection { list: false, .. } => return None,
        };
        let container = Self::innermost(value)?;
        if value.has_any_proxy() || container.has_any_proxy() {
            return None;
        }
        if let Some(item) = Self::item(container) {
            Some((Some(container), item, true))
        } else if matches!(
            container.ty,
            Type::User(UserType::Struct(_) | UserType::Enum(_))
        ) {
            Some((Some(container), container, false))
        } else {
            None
        }
    }

    pub fn materialized_rows(self) -> Option<Self> {
        match self {
            Self::Foreign(value) => value.is_list().then_some(Self::Foreign(value)),
            Self::Reflected {
                value,
                pipeline_rows,
            } => Self::item(Self::innermost(pipeline_rows.unwrap_or(value))?).map(Self::List),
            Self::Serialized(value) => Self::item(Self::innermost(value)?).map(Self::List),
            list @ (Self::List(_) | Self::Projection { list: true, .. }) => Some(list),
            Self::Projection { list: false, .. } => None,
        }
    }

    /// Derive the element shape selected by `pick` from a list-shaped pipeline input.
    pub fn picked_item(self) -> Result<Option<Self>> {
        match self {
            Self::Foreign(value) => Ok(Some(Self::Foreign(value.picked_item()?))),
            Self::Reflected {
                value,
                pipeline_rows,
            } => {
                let Some(container) = Self::innermost(pipeline_rows.unwrap_or(value)) else {
                    return Ok(None);
                };
                if matches!(container.def, Def::DynamicValue(_)) {
                    return Ok(None);
                }
                let Some(item) = Self::item(container) else {
                    bail!("pick requires a list input, got {}", container.type_name());
                };
                Ok(Some(Self::reflected(item)))
            }
            Self::Serialized(value) => {
                let Some(container) = Self::innermost(value) else {
                    return Ok(None);
                };
                if matches!(container.def, Def::DynamicValue(_)) {
                    return Ok(None);
                }
                let Some(item) = Self::item(container) else {
                    bail!("pick requires a list input, got {}", container.type_name());
                };
                Ok(Some(Self::Serialized(item)))
            }
            Self::List(item) => Ok(Some(Self::Serialized(item))),
            Self::Projection { fields, list: true } => Ok(Some(Self::Projection {
                fields,
                list: false,
            })),
            Self::Projection { list: false, .. } => Err(eyre::eyre!("pick requires a list input")),
        }
    }

    pub fn selected(self, args: &SelectCommand) -> Result<Option<Self>> {
        let (value, row_list, serialized) = match self {
            Self::Foreign(value) => return Ok(Some(Self::Foreign(value.selected(args)?))),
            Self::Reflected { value, .. } => (value, false, false),
            Self::Serialized(value) => (value, false, true),
            Self::List(item) => (item, true, true),
            Self::Projection {
                fields: projected,
                list,
            } => {
                let available: Vec<_> = projected
                    .iter()
                    .map(|(name, shape)| (name.as_str(), *shape))
                    .collect();
                return Self::project_fields(
                    args.selected_fields()?,
                    list,
                    &available,
                    "the previous projection",
                );
            }
        };
        let uses_proxy = value.has_any_proxy();
        let Some(value) = Self::innermost(value) else {
            return Ok(None);
        };
        if !row_list
            && !(serialized && uses_proxy)
            && matches!(
                value.scalar_type(),
                Some(ScalarType::Str | ScalarType::String | ScalarType::CowStr)
            )
        {
            return Ok(Some(Self::reflected(String::SHAPE)));
        }
        let item = if row_list { None } else { Self::item(value) };
        let list = row_list || item.is_some();
        let record = if let Some(item) = item {
            let Some(record) = Self::innermost(item) else {
                return Ok(None);
            };
            record
        } else {
            value
        };
        // A map has open keys. Serialized wrappers, enum variants and flattened
        // fields can also change the keys from those declared on the Rust type.
        if matches!(record.def, Def::DynamicValue(_) | Def::Map(_))
            || serialized
                && (uses_proxy
                    || item.is_some_and(Shape::has_any_proxy)
                    || record.has_any_proxy()
                    || matches!(record.def, Def::Option(_) | Def::Result(_))
                    || matches!(record.ty, Type::User(UserType::Enum(_)))
                    || SelectCommand::selectable_fields(record).any(facet::Field::is_flattened))
        {
            return Ok(None);
        }
        let available: Vec<_> = SelectCommand::selectable_fields(record)
            .map(|field| (field.effective_name(), field.shape()))
            .collect();
        Self::project_fields(
            args.selected_fields()?,
            list,
            &available,
            record.type_name(),
        )
    }

    fn project_fields(
        fields: Vec<String>,
        list: bool,
        available: &[(&str, &'static Shape)],
        source: impl Display,
    ) -> Result<Option<Self>> {
        let mut selected = Vec::with_capacity(fields.len());
        let mut missing = Vec::new();
        for key in fields {
            let find = |field| {
                available
                    .iter()
                    .find(|(name, _)| *name == field)
                    .map(|(_, shape)| *shape)
            };
            if let Some(shape) = find(key.as_str()) {
                selected.push((key, shape));
                continue;
            }
            let mut shape = None;
            for part in key.split('.') {
                let (field, indices) =
                    SelectCommand::indexed_field(part).unwrap_or((part, Vec::new()));
                let next = if let Some(container) = shape {
                    let Some(container) = Self::innermost(container) else {
                        return Ok(None);
                    };
                    if matches!(
                        container.def,
                        Def::DynamicValue(_) | Def::Map(_) | Def::Option(_) | Def::Result(_)
                    ) || container.has_any_proxy()
                    {
                        return Ok(None);
                    }
                    SelectCommand::selectable_fields(container)
                        .find(|f| f.effective_name() == field)
                        .map(|f| f.shape())
                } else {
                    find(field)
                };
                let Some(mut member) = next else {
                    shape = None;
                    break;
                };
                for index in indices {
                    let Some(container) = Self::innermost(member) else {
                        return Ok(None);
                    };
                    if matches!(
                        container.def,
                        Def::DynamicValue(_) | Def::Option(_) | Def::Result(_)
                    ) || container.has_any_proxy()
                    {
                        return Ok(None);
                    }
                    let Some(item) = Self::item(container) else {
                        bail!(
                            "cannot select {key:?} on {source}: expected a list before index {index}"
                        );
                    };
                    member = item;
                }
                shape = Some(member);
            }
            if let Some(shape) = shape {
                selected.push((key, shape));
            } else {
                missing.push(format!("{key:?}"));
            }
        }
        if !missing.is_empty() {
            let missing = missing.join(", ");
            if available.is_empty() {
                bail!(
                    "select cannot find {missing} on {source}. This type has no selectable fields."
                );
            }
            let names = available
                .iter()
                .map(|(name, _)| format!("{name:?}"))
                .collect::<Vec<_>>()
                .join(", ");
            bail!("select cannot find {missing} on {source}. Selectable fields are {names}.");
        }
        Ok(Some(match selected.as_slice() {
            [(_, shape)] if list => Self::List(shape),
            [(_, shape)] => Self::Serialized(shape),
            _ => Self::Projection {
                fields: selected,
                list,
            },
        }))
    }

    pub fn describe(self, depth: usize, scope: &CancellationScope) -> Result<Vec<ShellShapeType>> {
        match self {
            Self::Foreign(value) => value.describe(depth, scope),
            Self::Reflected { value, .. } | Self::Serialized(value) => {
                ShellShapeType::describe(value, depth, scope)
            }
            Self::List(item) => ShellShapeType::describe_list(item, depth, scope),
            Self::Projection { fields, list } => {
                ShellShapeType::describe_projection(fields, list, depth, scope)
            }
        }
    }

    pub(crate) fn item(shape: &'static Shape) -> Option<&'static Shape> {
        match shape.def {
            Def::Array(array) => Some(array.t()),
            Def::Slice(slice) => Some(slice.t()),
            Def::List(list) => Some(list.t()),
            _ => None,
        }
    }

    pub(crate) fn innermost(mut shape: &'static Shape) -> Option<&'static Shape> {
        let mut visited = HashSet::new();
        while visited.insert(shape) {
            let next = match shape.def {
                Def::Pointer(pointer) if pointer.vtable.borrow_fn.is_some() => pointer.pointee(),
                // Collections also set `inner` to their item type. Follow it only
                // when Facet can unwrap the value, as `Peek::innermost_peek` does.
                _ if shape.vtable.has_try_borrow_inner() => shape.inner,
                _ => None,
            };
            let Some(inner) = next else {
                return Some(shape);
            };
            shape = inner;
        }
        None
    }
}
