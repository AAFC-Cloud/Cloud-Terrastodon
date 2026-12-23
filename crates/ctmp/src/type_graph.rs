use crate::Thing;
use eyre::Result;
use eyre::ensure;
use facet::Def;
use facet::Facet;
use facet::Field;
use facet::Shape;
use facet::StructKind;
use facet::Type;
use facet::UserType;
use jiff::Timestamp;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::PathBuf;
use url::Url;
use uuid::Uuid;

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

    /// Bind the provider's playback types before exporting the command tree.
    pub fn bind_playback<I: Facet<'static>, S: Facet<'static>>(&mut self) -> Result<()> {
        ensure!(
            self.seen.is_empty()
                && !self.bindings.contains_key(I::SHAPE)
                && !self.bindings.contains_key(S::SHAPE)
                && !I::SHAPE.is_shape(S::SHAPE),
            "playback contracts require two unbound shapes"
        );
        self.bindings
            .insert(I::SHAPE, crate::PLAYBACK_INTERRUPTION_TYPE_ID.into());
        self.bindings
            .insert(S::SHAPE, crate::PLAYBACK_STATE_TYPE_ID.into());
        Ok(())
    }

    /// Bind the shared CTMP chat model-backend contract types before exporting the command tree.
    pub fn bind_model_backend(&mut self) -> Result<()> {
        self.bind::<crate::ModelBackendListResponse>("ctmp", "ModelBackendList")?;
        self.bind::<crate::ModelBackendInfo>("ctmp", "ModelBackendInfo")?;
        self.bind::<crate::ModelBackendChatRequest>("ctmp", "ModelBackendChatRequest")?;
        self.bind::<crate::ModelBackendChatFrame>("ctmp", "ModelBackendChatFrame")?;
        self.bind::<crate::ModelBackendMessage>("ctmp", "ModelBackendMessage")?;
        self.bind::<crate::ModelBackendRole>("ctmp", "ModelBackendRole")?;
        self.bind::<crate::ModelBackendToolCall>("ctmp", "ModelBackendToolCall")?;
        self.bind::<crate::ModelBackendToolDefinition>("ctmp", "ModelBackendToolDefinition")?;
        self.bind::<crate::ModelBackendUsage>("ctmp", "ModelBackendUsage")?;
        Ok(())
    }

    pub fn finish(self) -> BTreeMap<String, Thing> {
        self.things
    }

    fn fields(&mut self, fields: &'static [Field]) -> Result<BTreeMap<String, String>> {
        let mut exported = BTreeMap::new();
        for field in fields {
            if field.should_skip_serializing_unconditional() {
                continue;
            }
            let name = field.effective_name();
            let target = field
                .effective_proxy(Some("json"))
                .map_or_else(|| field.shape(), |proxy| proxy.shape);
            let id = self.export(target)?;
            if field.is_flattened() {
                let Some(Thing::Record(fields)) = self.things.get(&id) else {
                    eyre::bail!("expected flattened record for {name}");
                };
                for (key, value) in fields {
                    ensure!(
                        exported.insert(key.clone(), value.clone()).is_none(),
                        "duplicate field {key}"
                    );
                }
                continue;
            }
            ensure!(
                exported.insert(name.to_owned(), id).is_none(),
                "duplicate field {name}"
            );
        }
        Ok(exported)
    }

    pub fn export(&mut self, shape: &'static Shape) -> Result<String> {
        let has_custom_proxy = shape.effective_proxy(Some("json")).is_some()
            && !matches!(shape.type_identifier, "ArbitraryJson" | "OpaqueBytes")
            && !shape.is_type::<Timestamp>()
            && !shape.is_type::<Url>()
            && !shape.is_type::<Uuid>()
            && !shape.is_type::<PathBuf>();
        // Structural containers derive their Thing ID from their exported element
        // IDs so shared CTMP contracts stay identical across multiple active mods
        // without colliding when two mods wrap distinct local types.
        if !self.bindings.contains_key(shape) && !has_custom_proxy {
            let structural = match shape.def {
                Def::List(list) => {
                    let inner = self.export(list.t())?;
                    Some((format!("core::List<{inner}>"), Thing::List(inner)))
                }
                Def::Set(set) => {
                    let inner = self.export(set.t())?;
                    Some((format!("core::List<{inner}>"), Thing::List(inner)))
                }
                Def::Array(array) => {
                    let inner = self.export(array.t())?;
                    Some((format!("core::List<{inner}>"), Thing::List(inner)))
                }
                Def::Slice(slice) => {
                    let inner = self.export(slice.t())?;
                    Some((format!("core::List<{inner}>"), Thing::List(inner)))
                }
                Def::NdArray(array) => {
                    let inner = self.export(array.t())?;
                    Some((format!("core::List<{inner}>"), Thing::List(inner)))
                }
                Def::Option(option) => {
                    let inner = self.export(option.t())?;
                    Some((format!("core::Option<{inner}>"), Thing::Optional(inner)))
                }
                Def::Pointer(pointer) => match pointer.pointee() {
                    Some(target) => {
                        let inner = self.export(target)?;
                        Some((format!("core::Pointer<{inner}>"), Thing::Pointer(inner)))
                    }
                    None => None,
                },
                Def::Map(map) => {
                    let key = self.export(map.k())?;
                    let value = self.export(map.v())?;
                    Some((
                        format!("core::Map<{key},{value}>"),
                        Thing::Map { key, value },
                    ))
                }
                Def::Result(result) => {
                    let ok = self.export(result.t())?;
                    let error = self.export(result.e())?;
                    Some((
                        format!("core::Result<{ok},{error}>"),
                        Thing::Result { ok, error },
                    ))
                }
                _ => None,
            };
            if let Some((id, thing)) = structural {
                self.things.insert(id.clone(), thing);
                return Ok(id);
            }
        }

        let id = self.bindings.get(shape).cloned().unwrap_or_else(|| {
            let owner = if shape.is_type::<String>()
                || shape.is_type::<Timestamp>()
                || shape.is_type::<Uuid>()
                || shape.is_type::<Url>()
                || shape.is_type::<PathBuf>()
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
        let thing = if let Some(proxy) = shape.effective_proxy(Some("json"))
            && has_custom_proxy
        {
            Thing::Pointer(self.export(proxy.shape)?)
        } else {
            match shape.def {
                _ if shape.is_type::<Timestamp>() => Thing::Scalar("Timestamp".into()),
                _ if shape.is_type::<Uuid>() => Thing::Scalar("Uuid".into()),
                _ if shape.is_type::<Url>() => Thing::Scalar("Url".into()),
                _ if shape.is_type::<PathBuf>() => Thing::Scalar("PathBuf".into()),
                _ if matches!(shape.type_identifier, "ArbitraryJson" | "OpaqueBytes") => {
                    Thing::Opaque
                }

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
                    Type::User(UserType::Struct(record)) => match record.kind {
                        _ if shape.is_transparent() && record.fields.len() == 1 => {
                            Thing::Pointer(self.export(record.fields[0].shape())?)
                        }
                        StructKind::Tuple | StructKind::TupleStruct => Thing::Tuple(
                            record
                                .fields
                                .iter()
                                .map(|field| self.export(field.shape()))
                                .collect::<Result<_>>()?,
                        ),
                        StructKind::Unit => Thing::Scalar("()".into()),
                        StructKind::Struct => Thing::Record(self.fields(record.fields)?),
                    },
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
                        if shape.is_untagged() {
                            Thing::Untagged(variants)
                        } else if let Some(tag) = shape.get_tag_attr() {
                            Thing::Tagged {
                                tag: tag.into(),
                                content: shape.get_content_attr().map(str::to_owned),
                                variants,
                            }
                        } else {
                            Thing::Enum(variants)
                        }
                    }
                    _ => Thing::Scalar(shape.type_name().to_string()),
                },
            }
        };
        self.things.insert(id.clone(), thing);
        Ok(id)
    }
}
