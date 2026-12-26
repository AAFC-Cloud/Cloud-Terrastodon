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
        .filter(|raw| json_token(raw.as_str()).starts_with('{'))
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
    (json_token(value) != "null").then_some(value)
}

/// RFC 8259 allows only these whitespace characters around a token. Use
/// the unmodified field for storage and pass all other input to the decoder.
pub(crate) fn json_token(value: &str) -> &str {
    value.trim_matches([' ', '\t', '\n', '\r'])
}

pub(crate) fn token<'a>(fields: &'a SceneFields, name: &str) -> Option<&'a str> {
    Some(json_token(fields.get(name)?.as_str()))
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
    // This predicate is on every walk over retained scene records. Match
    // native JSON booleans directly and preserve the decoder's behavior for
    // nonstandard values in imported files.
    match token(fields, "isDeleted") {
        None | Some("false") => false,
        Some("true") => true,
        Some(other) => facet_json::from_str::<bool>(other).unwrap_or(false),
    }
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
    if let Some(updated) = edited(element, change)? {
        *element = updated;
        return Ok(true);
    }
    Ok(false)
}

/// Build the next version once. Callers that share prior revisions can
/// replace the record directly without first copying its old fields.
pub(crate) fn edited(
    element: &SceneFields,
    change: impl FnOnce(&mut SceneFields) -> Result<()>,
) -> Result<Option<SceneFields>> {
    let mut updated = element.clone();
    change(&mut updated)?;
    if updated == *element {
        return Ok(None);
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
    Ok(Some(updated))
}

#[cfg(test)]
mod tests {
    use super::SceneFieldViews;
    use super::SceneFields;
    use super::file_map;
    use super::non_null;

    #[test]
    #[allow(
        clippy::disallowed_types,
        reason = "The transport test must supply exact raw tokens without parser normalization."
    )]
    fn only_json_whitespace_can_pad_an_absent_field() {
        use facet_json::RawJson;

        for (raw, expected) in [
            ("null", None),
            ("\t \nnull \r", None),
            ("\"null\"", Some("\"null\"")),
            ("\u{00a0}null", Some("\u{00a0}null")),
            ("null\u{2009}", Some("null\u{2009}")),
            ("\u{000b}null\u{000b}", Some("\u{000b}null\u{000b}")),
        ] {
            let mut head = SceneFieldViews::new();
            head.insert("files".into(), RawJson::new(raw));
            assert_eq!(file_map(&head), expected);
            let mut fields = SceneFields::new();
            fields.insert("boundElements".into(), RawJson::from_owned(raw.to_owned()));
            assert_eq!(non_null(&fields, "boundElements"), expected);
        }
    }
}
