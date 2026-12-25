use eyre::Context;
use eyre::Result;
use facet::Facet;
#[allow(
    clippy::disallowed_types,
    reason = "The scene editor retains raw document fields independently of Azure domain types."
)]
use facet_json::RawJson;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

// Opaque fields deliberately retain their original JSON representation. An
// interactive edit must not drop future element kinds, images, customData,
// tombstones, or integer precision that this crate does not interpret.
#[allow(
    clippy::disallowed_types,
    reason = "Lossless scene editing preserves unmodeled fields and numeric representations without an Azure dependency."
)]
pub(crate) type SceneFields = BTreeMap<String, RawJson<'static>>;

// The pinned Facet implementation requires 'static values for BTreeMap.
// Borrow while parsing. Retained fields use the ordered representation above.
#[allow(
    clippy::disallowed_types,
    reason = "Excalidraw transport borrows opaque JSON to avoid copying entire embedded file maps."
)]
pub(crate) type SceneFieldViews<'a> = HashMap<String, RawJson<'a>>;

pub(crate) fn envelope_type(header: &SceneFieldViews<'_>) -> Option<String> {
    read_string(header.get("type")?.as_str())
}

/// Retain unknown fields only after detaching any large embedded data.
pub(crate) fn retain_fields(fields: SceneFieldViews<'_>) -> SceneFields {
    fields
        .into_iter()
        .map(|(key, value)| (key, value.into_owned()))
        .collect()
}

/// Only object-valued extensions have fields that CT can edit. Preserve
/// scalar or null custom data verbatim. An unreadable object is an error.
pub(crate) fn custom_data(fields: &SceneFields) -> Result<Option<SceneFields>> {
    fields
        .get("customData")
        .filter(|raw| raw.as_str().trim_start().starts_with('{'))
        .map(|raw| facet_json::from_str(raw.as_str()))
        .transpose()
        .wrap_err("Reading Excalidraw customData")
}

/// Optional Excalidraw fields can be absent or explicitly null. Interpret
/// both the same way while preserving the original field through edits.
pub(crate) fn non_null<'a>(fields: &'a SceneFields, name: &str) -> Option<&'a str> {
    non_null_value(fields.get(name)?.as_str())
}

/// A borrowed file map can contain every original image in a scene.
/// Check for a null token without taking ownership or rewriting its bytes.
pub(crate) fn file_map<'a>(header: &'a SceneFieldViews<'_>) -> Option<&'a str> {
    non_null_value(header.get("files")?.as_str())
}

fn non_null_value(value: &str) -> Option<&str> {
    (value.trim() != "null").then_some(value)
}

pub(crate) fn string(fields: &SceneFields, name: &str) -> Option<String> {
    read_string(fields.get(name)?.as_str())
}

fn read_string(raw: &str) -> Option<String> {
    // Excalidraw writes null for absent optional fields such as containerId.
    // Decoding directly as String coerces null into "null", which would turn
    // an unbound label into a reference to a nonexistent container.
    facet_json::from_str::<Option<String>>(raw).ok().flatten()
}

pub(crate) fn number(fields: &SceneFields, name: &str) -> Option<f64> {
    facet_json::from_str(fields.get(name)?.as_str()).ok()
}

pub(crate) fn deleted(fields: &SceneFields) -> bool {
    fields
        .get("isDeleted")
        .and_then(|value| facet_json::from_str::<bool>(value.as_str()).ok())
        .unwrap_or(false)
}

/// Generated log rows are output, even when an event quotes a control label.
/// Their native grouping is presentation ownership, not an input identifier.
pub(crate) fn log_output(fields: &SceneFields) -> bool {
    fields
        .get("groupIds")
        .and_then(|value| facet_json::from_str::<Vec<String>>(value.as_str()).ok())
        .is_some_and(|groups| groups.iter().any(|group| group.starts_with("ct-log-")))
}

#[allow(
    clippy::disallowed_types,
    reason = "Updated scene fields are encoded into the editor's retained JSON representation."
)]
pub(crate) fn set<'a, T: Facet<'a>>(fields: &mut SceneFields, name: &str, value: &T) -> Result<()> {
    fields.insert(
        name.into(),
        RawJson::from_owned(facet_json::to_string(value)?),
    );
    Ok(())
}

pub(crate) fn text(fields: &SceneFields) -> Option<String> {
    (string(fields, "type").as_deref() == Some("text"))
        .then(|| string(fields, "text"))
        .flatten()
}

/// Apply an element edit without losing opaque fields or bumping an unchanged
/// element's version. Validate the next version before replacing the original.
pub(crate) fn edit(
    element: &mut SceneFields,
    change: impl FnOnce(&mut SceneFields) -> Result<()>,
) -> Result<bool> {
    let mut updated = element.clone();
    change(&mut updated)?;
    if updated == *element {
        return Ok(false);
    }
    let version = element
        .get("version")
        .map(|value| facet_json::from_str::<u64>(value.as_str()))
        .transpose()
        .wrap_err("edited element version must be a nonnegative integer")?
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| {
            eyre::eyre!("edited element version cannot be incremented beyond u64::MAX")
        })?;
    set(&mut updated, "version", &version)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    set(&mut updated, "updated", &(now.as_millis() as u64))?;
    set(
        &mut updated,
        "versionNonce",
        &((now.as_nanos() as u32 ^ version as u32) & 0x7fff_ffff),
    )?;
    *element = updated;
    Ok(true)
}
