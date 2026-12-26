use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::edited;
use crate::interactive_scene_fields::number;
use crate::interactive_scene_fields::token;
use eyre::Result;
use facet::Facet;
use std::ops::Deref;
use std::sync::Arc;

/// An element or file's editable wire fields. Revisions and clipboard
/// selections share untouched records. Editing a field detaches only its
/// record, so an in-flight save and its reader always see a stable value.
/// Both managed and portable JSON retain the original object shape.
#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(transparent)]
pub(super) struct CanvasRecord(Arc<SceneFields>);

impl From<SceneFields> for CanvasRecord {
    fn from(fields: SceneFields) -> Self {
        Self(Arc::new(fields))
    }
}

impl Deref for CanvasRecord {
    type Target = SceneFields;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// A translation reads x and y twice and the dimensions once. For plain
/// pixel values avoid setting up another reflected reader each time.
/// Integer parts in the i32 range convert exactly. A fractional coordinate
/// uses the same f64 parser as the pinned Facet JSON float scanner.
/// Preserve its general path for exponents, signed integer zero, larger
/// values, nonstandard scalars and unusual signs or padding.
pub(super) fn coordinate(fields: &SceneFields, key: &str) -> Option<f64> {
    let raw = token(fields, key)?;
    let (whole, fraction) = match raw.split_once('.') {
        Some((whole, digits)) => (whole, Some(digits)),
        None => (raw, None),
    };
    if matches!(
        whole.as_bytes(),
        [b'0'] | [b'1'..=b'9', ..] | [b'-', b'1'..=b'9', ..]
    ) && let Ok(value) = whole.parse::<i32>()
    {
        match fraction {
            None => return Some(f64::from(value)),
            Some(digits)
                if !digits.is_empty()
                    && digits.bytes().all(|b| b.is_ascii_digit())
                    && let Ok(scalar) = raw.parse::<f64>() =>
            {
                return Some(scalar);
            }
            Some(_) => {}
        }
    }
    number(fields, key)
}

impl CanvasRecord {
    /// Reuse an encoding only while the two immutable records share storage.
    pub fn shares_fields(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// The projection may reuse style and image metadata only if every
    /// other field, including unknown extensions, is unchanged. Compare
    /// raw tokens, preserving any differences in numeric representation.
    pub fn same_except_position(&self, other: &Self) -> bool {
        fn stable(row: &CanvasRecord) -> impl Iterator<Item = (&str, &str)> {
            row.iter()
                .filter(|(key, _)| {
                    !matches!(
                        key.as_str(),
                        "x" | "y" | "updated" | "version" | "versionNonce"
                    )
                })
                .map(|(key, value)| (key.as_str(), value.as_str()))
        }
        stable(self).eq(stable(other))
    }

    /// A versioned edit also validates element metadata. Replace the
    /// record only when the change succeeds and actually changes a field.
    pub fn edit(&mut self, change: impl FnOnce(&mut SceneFields) -> Result<()>) -> Result<()> {
        if let Some(updated) = edited(self, change)? {
            *self = updated.into();
        }
        Ok(())
    }

    /// Detach only when replacing an unversioned field, for example
    /// assigning fresh IDs to a clipboard selection or an image file.
    pub fn make_mut(&mut self) -> &mut SceneFields {
        Arc::make_mut(&mut self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::SceneFields;
    use super::coordinate;
    use super::number;

    #[test]
    #[allow(
        clippy::disallowed_types,
        reason = "Compare exact editor wire tokens, including padding and signed zero, without re-encoding them."
    )]
    fn coordinate_shortcut_keeps_wire_precision_and_import_behavior() {
        use facet_json::RawJson;

        let mut fields = SceneFields::new();
        for value in [
            "0",
            "-0",
            "1",
            "-1",
            "\r\n -16 \t",
            "2147483647",
            "-2147483648",
            "2147483648",
            "-2147483649",
            "9007199254740993",
            "1.25",
            "0.123456789123456789",
            "-0.123456",
            "-571.9270000000001",
            "0.00000000000000000001",
            "2147483647.666",
            "2147483648.666",
            "3.0e-3",
            "5.",
            ".5",
            "1.2.3",
            "01.5",
            "1.-5",
            "4.e2",
            "-0.0",
            "1.6e-9",
            "1e309",
            "null",
            "\"30\"",
            "+3",
            "03",
            "-01",
            "\u{00a0}9",
        ] {
            fields.insert("x".into(), RawJson::from_owned(value.to_owned()));
            assert_eq!(
                coordinate(&fields, "x").map(f64::to_bits),
                number(&fields, "x").map(f64::to_bits),
                "{value:?}"
            );
        }
    }
}
