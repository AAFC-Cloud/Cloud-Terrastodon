use crate::SelectCommand;
use crate::ShellShapeType;
use crate::result_projection::ResultProjection;
use crate::shell_shape_member::ShellShapeMember;
use cloud_terrastodon_ctmp::Thing;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use facet_value::Value;
use jiff::Timestamp;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct ForeignShape {
    root: String,
    things: Arc<BTreeMap<String, Thing>>,
}

impl ForeignShape {
    pub(crate) fn is_string(&self) -> bool {
        self.root == "core::String"
    }

    pub(crate) fn is_text_result(&self) -> bool {
        matches!(self.inner(&self.root), Some(Thing::Result { ok, error })
            if ok == "core::String" && error == "core::String")
    }

    pub(crate) fn new(root: String, things: BTreeMap<String, Thing>) -> Self {
        Self {
            root,
            things: Arc::new(things),
        }
    }

    fn inner<'a>(&'a self, mut id: &'a str) -> Option<&'a Thing> {
        let mut visited = BTreeSet::new();
        while visited.insert(id) {
            match self.things.get(id)? {
                Thing::Pointer(to) => id = to,
                other => return Some(other),
            }
        }
        None
    }

    pub fn is_list(&self) -> bool {
        matches!(self.inner(&self.root), Some(Thing::List(_)))
    }

    pub(crate) fn into_list(mut self) -> Self {
        if self.is_list() {
            return self;
        }
        let item = self.root.clone();
        self.root = self.insert(Thing::List(item));
        self
    }

    /// Return the row input contract for collection operators (`map`, `select`, `where`).
    pub(crate) fn row_input(&self) -> Option<(Option<&'static Shape>, &'static Shape, bool)> {
        match self.inner(&self.root)? {
            Thing::List(item_id) => Some((None, self.static_shape(item_id), true)),
            Thing::Record(_) | Thing::Enum(_) | Thing::Tagged { .. } | Thing::Untagged(_) => {
                Some((None, Value::SHAPE, false))
            }
            _ => None,
        }
    }

    fn static_shape(&self, id: &str) -> &'static Shape {
        match self.inner(id) {
            Some(Thing::Scalar(name)) => match name.as_str() {
                "String" | "str" | "Url" => String::SHAPE,
                "bool" => bool::SHAPE,
                "char" => char::SHAPE,
                "()" => <()>::SHAPE,
                "i8" => i8::SHAPE,
                "i16" => i16::SHAPE,
                "i32" => i32::SHAPE,
                "i64" => i64::SHAPE,
                "isize" => isize::SHAPE,
                "u8" => u8::SHAPE,
                "u16" => u16::SHAPE,
                "u32" => u32::SHAPE,
                "u64" => u64::SHAPE,
                "usize" => usize::SHAPE,
                "f32" => f32::SHAPE,
                "f64" => f64::SHAPE,
                "Timestamp" => Timestamp::SHAPE,
                "Uuid" => Uuid::SHAPE,
                "PathBuf" => PathBuf::SHAPE,
                _ => Value::SHAPE,
            },
            Some(Thing::Result { ok, error })
                if ok == "core::String" && error == "core::String" =>
            {
                std::result::Result::<String, String>::SHAPE
            }
            _ => Value::SHAPE,
        }
    }

    /// Return the declared field names when this shape describes a record or list of records.
    pub fn record_fields(&self) -> Option<Vec<String>> {
        let target = match self.inner(&self.root)? {
            Thing::List(item) => self.inner(item)?,
            other => other,
        };
        match target {
            Thing::Record(fields) => Some(fields.keys().cloned().collect()),
            _ => None,
        }
    }

    /// True when this shape describes a list whose items are scalars.
    pub fn is_scalar_list(&self) -> bool {
        matches!(
            self.inner(&self.root),
            Some(Thing::List(item)) if matches!(self.inner(item), Some(Thing::Scalar(_)))
        )
    }

    pub(crate) fn picked_item(self) -> Result<Self> {
        let Some(Thing::List(item)) = self.inner(&self.root) else {
            eyre::bail!("pick requires a list input, got {}", self.root);
        };
        Ok(Self {
            root: item.clone(),
            things: self.things,
        })
    }

    pub(crate) fn has_result_items(&self) -> bool {
        let item = match self.inner(&self.root) {
            Some(Thing::List(row)) => self.inner(row),
            other => other,
        };
        matches!(item, Some(Thing::Result { .. }))
    }

    pub(crate) fn project_variant(mut self, projection: ResultProjection<'_>) -> Result<Self> {
        let list = self.is_list();
        let item_id = match self.inner(&self.root) {
            Some(Thing::List(row)) => row,
            _ => &self.root,
        };
        let item = self
            .inner(item_id)
            .ok_or_else(|| eyre!("unknown type {item_id}"))?;
        let payload = match (item, projection) {
            (Thing::Result { ok, error }, ResultProjection::Match(name)) => {
                if name.eq_ignore_ascii_case("Ok") {
                    ok.clone()
                } else {
                    ensure!(
                        name.eq_ignore_ascii_case("Err"),
                        "expected Ok or Err, got {name}"
                    );
                    error.clone()
                }
            }
            (Thing::Result { ok, .. }, _) => ok.clone(),
            (Thing::Optional(inner), _) => {
                if let ResultProjection::Match(name) = projection {
                    ensure!(
                        name.eq_ignore_ascii_case("Some"),
                        "Option only carries a payload in Some"
                    );
                }
                inner.clone()
            }
            (Thing::Scalar(name), ResultProjection::Healthy) if name == "bool" => item_id.clone(),
            (Thing::Enum(variants), ResultProjection::Match(name)) => {
                let (_, fields) = variants
                    .iter()
                    .find(|(variant, _)| variant.eq_ignore_ascii_case(name))
                    .ok_or_else(|| eyre!("{item_id} has no variant {name}"))?;
                match fields.len() {
                    0 => "core::Unit".to_owned(),
                    1 => fields
                        .values()
                        .next()
                        .ok_or_else(|| eyre!("missing payload"))?
                        .clone(),
                    _ => {
                        let record = Thing::Record(fields.clone());
                        self.insert(record)
                    }
                }
            }
            _ => return Err(eyre!("{}", projection.invalid_type())),
        };
        self.root = if list || !matches!(projection, ResultProjection::Try) {
            self.insert(Thing::List(payload))
        } else {
            payload
        };
        Ok(self)
    }

    fn insert(&mut self, value: Thing) -> String {
        // Exported names are qualified. Pipeline-local types cannot shadow one.
        let id = format!("#projection-{}", self.things.len());
        Arc::make_mut(&mut self.things).insert(id.clone(), value);
        id
    }

    pub(crate) fn selected(mut self, args: &SelectCommand) -> Result<Self> {
        let list = self.is_list();
        let source = match self.inner(&self.root) {
            Some(Thing::List(row)) => self.inner(row),
            value => value,
        };
        let Some(Thing::Record(fields)) = source else {
            eyre::bail!("{} has no statically selectable fields", self.root);
        };
        let mut projected = BTreeMap::new();
        for key in args.selected_fields()? {
            let mut id = fields.get(&key);
            if id.is_none() {
                for part in key.split('.') {
                    let members = if let Some(parent) = id {
                        let Some(Thing::Record(members)) = self.inner(parent) else {
                            eyre::bail!("cannot select {key:?}, expected a record before {part:?}");
                        };
                        members
                    } else {
                        fields
                    };
                    let (field, indices) =
                        SelectCommand::indexed_field(part).unwrap_or((part, vec![]));
                    let mut member = members
                        .get(field)
                        .ok_or_else(|| eyre!("select cannot find {key:?} on {}", self.root))?;
                    for index in indices {
                        let Some(Thing::List(item)) = self.inner(member) else {
                            eyre::bail!(
                                "cannot select {key:?}, expected a list before index {index}"
                            );
                        };
                        member = item;
                    }
                    id = Some(member);
                }
            }
            let id = id.ok_or_else(|| eyre!("missing selector"))?;
            ensure!(
                projected.insert(key, id.clone()).is_none(),
                "duplicate projection"
            );
        }
        let row = if projected.len() == 1 {
            let Some((_, value)) = projected.pop_first() else {
                eyre::bail!("expected one projected field");
            };
            value
        } else {
            self.insert(Thing::Record(projected))
        };
        self.root = if list {
            self.insert(Thing::List(row))
        } else {
            row
        };
        Ok(self)
    }

    fn name(&self, id: &str) -> String {
        if id.starts_with('#') {
            return match self.things.get(id) {
                Some(Thing::List(item)) => format!("Vec<{}>", self.name(item)),
                _ => "Projection".to_owned(),
            };
        }
        id.strip_prefix("core::").unwrap_or(id).to_owned()
    }

    pub(crate) fn describe<'a>(
        &'a self,
        depth: usize,
        scope: &CancellationScope,
    ) -> Result<Vec<ShellShapeType>> {
        let mut queue = vec![(&self.root, 1)];
        let mut seen = BTreeMap::from([(&self.root, 0)]);
        let mut types = Vec::new();
        while types.len() < queue.len() {
            scope.bail_if_cancelled()?;
            let (id, level) = queue[types.len()];
            let mut members = Vec::new();
            let mut add = |name: String, target: &'a String| {
                let index = if level < depth {
                    Some(*seen.entry(target).or_insert_with(|| {
                        queue.push((target, level + 1));
                        queue.len() - 1
                    }))
                } else {
                    None
                };
                members.push(ShellShapeMember::new(name, self.name(target), index));
            };
            match self
                .things
                .get(id)
                .ok_or_else(|| eyre!("unknown type {id}"))?
            {
                Thing::List(item) => add("item".into(), item),
                Thing::Record(fields) => {
                    for (name, value) in fields {
                        add(name.clone(), value);
                    }
                }
                Thing::Optional(t) | Thing::Pointer(t) => add("value".into(), t),
                Thing::Map { key, value } => {
                    add("key".into(), key);
                    add("value".into(), value);
                }
                Thing::Result { ok, error } => {
                    add("Ok".into(), ok);
                    add("Err".into(), error);
                }
                Thing::Enum(variants) => {
                    for (variant, fields) in variants {
                        for (name, value) in fields {
                            add(format!("{variant}.{name}"), value);
                        }
                    }
                }
                _ => {}
            }
            types.push(ShellShapeType {
                type_name: self.name(id),
                members,
            });
        }
        Ok(types)
    }
}
