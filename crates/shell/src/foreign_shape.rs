use crate::SelectCommand;
use crate::ShellShapeType;
use crate::shell_shape_member::ShellShapeMember;
use cloud_terrastodon_ctmp::Thing;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;

#[derive(Clone)]
pub struct ForeignShape {
    root: String,
    things: Arc<BTreeMap<String, Thing>>,
}

impl ForeignShape {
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

    pub(crate) fn is_list(&self) -> bool {
        matches!(self.inner(&self.root), Some(Thing::List(_)))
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
            let (field, indices) = if fields.contains_key(&key) {
                (key.as_str(), vec![])
            } else {
                SelectCommand::indexed_field(&key).unwrap_or((&key, vec![]))
            };
            let mut id = fields
                .get(field)
                .ok_or_else(|| eyre!("select cannot find {key:?} on {}", self.root))?;
            for index in indices {
                let Some(Thing::List(item)) = self.inner(id) else {
                    eyre::bail!("cannot select {key:?}, expected a list before index {index}");
                };
                id = item;
            }
            ensure!(
                projected.insert(key, id.clone()).is_none(),
                "duplicate projection"
            );
        }
        let row = if projected.len() == 1 {
            projected.pop_first().unwrap().1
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
