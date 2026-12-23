use crate::ModDescriptor;
use crate::Thing;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet_value::VObject;
use facet_value::Value;
use jiff::Timestamp;
use std::collections::BTreeMap;
use url::Url;
use uuid::Uuid;

/// Validate the actual JSON representation, without executing provider codecs.
pub fn validate_ctmp_payload(d: &ModDescriptor, id: &str, json: &str) -> Result<Value> {
    let value = facet_json::from_str::<Value>(json)?;
    check(d, id, &value, 0)?;
    Ok(value)
}

/// Validate command arguments against the command's input record, permitting
/// omitted top-level fields whose reflected CLI argument declares a default.
pub(crate) fn validate_ctmp_arguments(
    d: &ModDescriptor,
    id: &str,
    arguments: &[crate::Argument],
    json: &str,
) -> Result<Value> {
    let value = facet_json::from_str::<Value>(json)?;
    if let Some(Thing::Record(fields)) = d.things.get(id) {
        record(d, fields, &value, 0, Some(arguments))?;
        return Ok(value);
    }
    check(d, id, &value, 0)?;
    Ok(value)
}
fn scalar(name: &str, v: &Value) -> bool {
    let number = v.as_number();
    macro_rules! integer {
        ($t:ty) => {
            number.is_some_and(|n| {
                n.is_integer()
                    && (n.to_i128().is_some_and(|v| <$t>::try_from(v).is_ok())
                        || n.to_u128().is_some_and(|v| <$t>::try_from(v).is_ok()))
            })
        };
    }
    match name {
        "bool" => v.is_bool(),
        "Timestamp" => v
            .as_string()
            .is_some_and(|s| s.as_str().parse::<Timestamp>().is_ok()),
        "Uuid" => v
            .as_string()
            .is_some_and(|s| Uuid::parse_str(s.as_str()).is_ok()),
        "Url" => v
            .as_string()
            .is_some_and(|s| Url::parse(s.as_str()).is_ok()),
        "String" | "str" | "PathBuf" => v.is_string(),
        "char" => v.as_string().is_some_and(|s| s.chars().count() == 1),
        "()" => v.is_null(),
        "ArbitraryJson" => true,
        "OpaqueBytes" => v
            .as_array()
            .is_some_and(|a| a.iter().all(|v| scalar("u8", v))),
        "u8" => integer!(u8),
        "u16" => integer!(u16),
        "u32" => integer!(u32),
        "u64" => integer!(u64),
        "u128" => integer!(u128),
        "usize" => integer!(usize),
        "i8" => integer!(i8),
        "i16" => integer!(i16),
        "i32" => integer!(i32),
        "i64" => integer!(i64),
        "i128" => integer!(i128),
        "isize" => integer!(isize),
        "f32" => number.is_some_and(|n| (n.to_f64_lossy() as f32).is_finite()),
        "f64" => number.is_some_and(|n| n.to_f64_lossy().is_finite()),
        _ => false,
    }
}
fn record(
    d: &ModDescriptor,
    fields: &BTreeMap<String, String>,
    v: &Value,
    depth: usize,
    command_arguments: Option<&[crate::Argument]>,
) -> Result<()> {
    let object = v.as_object().ok_or_else(|| eyre!("expected record"))?;
    for (key, _) in object.iter() {
        ensure!(fields.contains_key(key.as_str()), "unknown field {key}");
    }
    for (field, ty) in fields {
        if let Some(value) = object.get(field) {
            check(d, ty, value, depth)?;
        } else {
            let has_cli_default = command_arguments
                .is_some_and(|args| args.iter().any(|arg| arg.name == *field && arg.has_default));
            ensure!(
                matches!(d.things.get(ty), Some(Thing::Optional(_))) || has_cli_default,
                "missing field {field}"
            );
        }
    }
    Ok(())
}
fn variant_payload(
    d: &ModDescriptor,
    fields: &BTreeMap<String, String>,
    payload: &Value,
    next: usize,
) -> Result<()> {
    if fields.is_empty() {
        ensure!(payload.is_null(), "expected unit variant");
        return Ok(());
    }
    if fields.len() == 1
        && let Some(t) = fields.get("0")
    {
        check(d, t, payload, next)?;
    } else if fields.contains_key("0") {
        let a = payload
            .as_array()
            .filter(|a| a.len() == fields.len())
            .ok_or_else(|| eyre!("wrong tuple arity"))?;
        for (i, x) in a.iter().enumerate() {
            check(
                d,
                fields
                    .get(&i.to_string())
                    .ok_or_else(|| eyre!("invalid tuple"))?,
                x,
                next,
            )?;
        }
    } else {
        record(d, fields, payload, next, None)?;
    }
    Ok(())
}

fn check(d: &ModDescriptor, id: &str, v: &Value, depth: usize) -> Result<()> {
    ensure!(depth < 96, "CTMP nesting limit at {id}");
    let next = depth + 1;
    match d
        .things
        .get(id)
        .ok_or_else(|| eyre!("undeclared Thing {id}"))?
    {
        Thing::Opaque => {
            let name = id.rsplit("::").next().unwrap_or_default();
            ensure!(
                matches!(name, "ArbitraryJson" | "OpaqueBytes") && scalar(name, v),
                "opaque Thing {id}"
            );
        }
        Thing::Scalar(name) => ensure!(scalar(name, v), "invalid {id}"),
        Thing::Optional(_) if v.is_null() => {}
        Thing::Pointer(t) | Thing::Optional(t) => check(d, t, v, next)?,
        Thing::List(t) => {
            for item in v.as_array().ok_or_else(|| eyre!("expected list"))?.iter() {
                check(d, t, item, next)?;
            }
        }
        Thing::Map { key, value } => {
            for (k, item) in v.as_object().ok_or_else(|| eyre!("expected map"))?.iter() {
                let Some(Thing::Scalar(name)) = d.things.get(key) else {
                    bail!("unsupported map key");
                };
                if matches!(
                    name.as_str(),
                    "String" | "str" | "PathBuf" | "Timestamp" | "Uuid" | "Url" | "char"
                ) {
                    ensure!(scalar(name, &Value::from(k.as_str())), "invalid map key");
                } else {
                    ensure!(
                        scalar(name, &facet_json::from_str(k.as_str())?),
                        "invalid map key"
                    );
                }
                check(d, value, item, next)?;
            }
        }
        Thing::Tuple(types) => {
            let items = v
                .as_array()
                .filter(|a| a.len() == types.len())
                .ok_or_else(|| eyre!("wrong tuple arity for {id}"))?;
            for (ty, item) in types.iter().zip(items.iter()) {
                check(d, ty, item, next)?;
            }
        }
        Thing::Untagged(variants) => ensure!(
            variants
                .values()
                .any(|fields| variant_payload(d, fields, v, next).is_ok()),
            "no matching variant of {id}"
        ),
        Thing::Tagged {
            tag,
            content,
            variants,
        } => {
            let object = v
                .as_object()
                .ok_or_else(|| eyre!("expected tagged object"))?;
            let fields = object
                .get(tag)
                .and_then(Value::as_string)
                .and_then(|name| variants.get(name.as_str()))
                .ok_or_else(|| eyre!("invalid tag {tag} for {id}"))?;
            if fields.is_empty() {
                ensure!(object.len() == 1, "unexpected unit payload");
            } else if let Some(key) = content {
                ensure!(object.len() == 2, "unexpected tagged fields");
                variant_payload(
                    d,
                    fields,
                    object.get(key).ok_or_else(|| eyre!("missing {key}"))?,
                    next,
                )?;
            } else {
                let mut payload = VObject::new();
                for (key, value) in object.iter() {
                    if key.as_str() != tag {
                        payload.insert(key.as_str(), value.clone());
                    }
                }
                variant_payload(d, fields, &Value::from(payload), next)?;
            }
        }
        Thing::Record(fields) => record(d, fields, v, next, None)?,
        Thing::Enum(variants) if v.is_string() => ensure!(
            v.as_string()
                .is_some_and(|s| variants.get(s.as_str()).is_some_and(BTreeMap::is_empty)),
            "invalid variant of {id}"
        ),
        kind @ (Thing::Enum(_) | Thing::Result { .. }) => {
            let obj = v
                .as_object()
                .filter(|o| o.len() == 1)
                .ok_or_else(|| eyre!("expected single variant of {id}"))?;
            let (tag, payload) = obj.iter().next().ok_or_else(|| eyre!("empty variant"))?;
            match kind {
                Thing::Result { ok, error } => check(
                    d,
                    match tag.as_str() {
                        "Ok" => ok,
                        "Err" => error,
                        _ => return Err(eyre!("invalid result")),
                    },
                    payload,
                    next,
                )?,
                Thing::Enum(variants) => {
                    let fields = variants
                        .get(tag.as_str())
                        .ok_or_else(|| eyre!("unknown variant {tag}"))?;
                    ensure!(!fields.is_empty(), "expected unit variant");
                    variant_payload(d, fields, payload, next)?;
                }
                _ => return Err(eyre!("invalid variant")),
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::TypeGraph;
    use facet::Facet;
    #[derive(Facet)]
    struct Reading {
        values: Vec<u8>,
        label: Option<String>,
    }
    #[test]
    fn exported_records() -> Result<()> {
        let mut graph = TypeGraph::new("test");
        let id = graph.export(Reading::SHAPE)?;
        let mut d = ModDescriptor {
            id: "test".into(),
            commands: vec![],
            things: graph.finish(),
        };
        validate_ctmp_payload(&d, &id, r#"{"values":[1,255],"label":"a"}"#)?;
        for bad in [
            r#"{"values":[256]}"#,
            r#"{"values":true}"#,
            r#"{"values":[],"other":1}"#,
        ] {
            assert!(validate_ctmp_payload(&d, &id, bad).is_err());
        }
        d.things.insert(id.clone(), Thing::Opaque);
        assert!(validate_ctmp_payload(&d, &id, "true").is_err());
        d.things.insert("test::ArbitraryJson".into(), Thing::Opaque);
        validate_ctmp_payload(&d, "test::ArbitraryJson", "true")?;
        Ok(())
    }
}
