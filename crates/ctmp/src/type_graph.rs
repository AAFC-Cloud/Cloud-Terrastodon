use crate::Thing;
use eyre::Result;
use eyre::ensure;
use facet::Def;
use facet::Facet;
use facet::Field;
use facet::Shape;
use facet::Type;
use facet::UserType;
use std::collections::BTreeMap;
use std::collections::HashMap;

/// Build a deterministic graph in the provider process. Explicit bindings
/// let a consumer re-export a shared contract with the original owner's ID.
pub struct TypeGraph {
    owner: String,
    bindings: HashMap<&'static Shape, String>,
    seen: HashMap<String, &'static Shape>,
    pub(crate) things: BTreeMap<String, Thing>,
}

impl TypeGraph {
    pub fn new(owner: &str) -> Self {
        Self {
            owner: owner.to_owned(),
            bindings: HashMap::new(),
            seen: HashMap::new(),
            things: BTreeMap::new(),
        }
    }

    pub fn bind<T: Facet<'static>>(&mut self, owner: &str, name: &str) -> Result<()> {
        ensure!(
            self.seen.is_empty(),
            "bind shared identities before exporting types"
        );
        ensure!(
            !self.bindings.contains_key(T::SHAPE),
            "duplicate binding for {name}"
        );
        self.bindings.insert(T::SHAPE, format!("{owner}::{name}"));
        Ok(())
    }

    pub fn finish(self) -> BTreeMap<String, Thing> {
        self.things
    }

    fn fields(&mut self, fields: &'static [Field]) -> Result<BTreeMap<String, String>> {
        let mut exported = BTreeMap::new();
        for field in fields {
            if field.is_sensitive() || field.should_skip_serializing_unconditional() {
                continue;
            }
            let name = field.effective_name();
            let id = self.export(field.shape())?;
            ensure!(
                exported.insert(name.to_owned(), id).is_none(),
                "duplicate field {name}"
            );
        }
        Ok(exported)
    }

    pub fn export(&mut self, shape: &'static Shape) -> Result<String> {
        let id = self.bindings.get(shape).cloned().unwrap_or_else(|| {
            let owner = if shape.is_type::<String>()
                || shape.scalar_type().is_some() && !matches!(shape.ty, Type::User(_))
            {
                "core"
            } else {
                &self.owner
            };
            format!("{owner}::{}", shape.type_name())
        });
        if let Some(previous) = self.seen.get(&id) {
            ensure!(
                previous.is_shape(shape),
                "ambiguous exported Thing {id}, assign a distinct name"
            );
            return Ok(id);
        }
        self.seen.insert(id.clone(), shape);
        let thing = match shape.def {
            _ if shape.has_any_proxy() => Thing::Opaque,
            Def::List(list) => Thing::List(self.export(list.t())?),
            Def::Set(set) => Thing::List(self.export(set.t())?),
            Def::Array(array) => Thing::List(self.export(array.t())?),
            Def::Slice(slice) => Thing::List(self.export(slice.t())?),
            Def::NdArray(array) => Thing::List(self.export(array.t())?),
            Def::Option(option) => Thing::Optional(self.export(option.t())?),
            Def::Pointer(pointer) => match pointer.pointee() {
                Some(target) => Thing::Pointer(self.export(target)?),
                None => Thing::Opaque,
            },
            Def::Map(map) => Thing::Map {
                key: self.export(map.k())?,
                value: self.export(map.v())?,
            },
            Def::Result(result) => Thing::Result {
                ok: self.export(result.t())?,
                error: self.export(result.e())?,
            },
            _ => match shape.ty {
                Type::User(UserType::Struct(record)) => Thing::Record(self.fields(record.fields)?),
                Type::User(UserType::Enum(enumeration)) => {
                    let mut variants = BTreeMap::new();
                    for variant in enumeration.variants {
                        let name = variant.effective_name();
                        ensure!(
                            variants
                                .insert(name.to_owned(), self.fields(variant.data.fields)?)
                                .is_none(),
                            "duplicate variant {name}"
                        );
                    }
                    Thing::Enum(variants)
                }
                _ => Thing::Scalar(shape.type_name().to_string()),
            },
        };
        self.things.insert(id.clone(), thing);
        Ok(id)
    }
}
