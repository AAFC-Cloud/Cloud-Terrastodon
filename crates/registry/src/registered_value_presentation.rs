use crate::Thing;
use crate::describe_shape;
use crate::registered_contracts;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use facet_reflect::Peek;
use jiff::Timestamp;
use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

/// Named custom table/cell presentation contract attached to a registered Facet `Thing`.
///
/// Multiple presentations may be registered for the same subject shape provided each
/// uses a distinct stable `id`. UI shells discover these descriptors by Facet `Shape`
/// and invoke [`Self::format_peek`] when a user selects that presentation.
pub struct RegisteredValuePresentation {
    pub subject_shape: &'static Shape,
    pub id: &'static str,
    pub label: &'static str,
    format: fn(Peek<'_, 'static>, Timestamp) -> Option<String>,
}

impl fmt::Debug for RegisteredValuePresentation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegisteredValuePresentation")
            .field("subject", &describe_shape(self.subject_shape))
            .field("id", &self.id)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl RegisteredValuePresentation {
    #[doc(hidden)]
    pub const fn new<T: Facet<'static>>(
        id: &'static str,
        label: &'static str,
        format: fn(Peek<'_, 'static>, Timestamp) -> Option<String>,
    ) -> Self {
        Self {
            subject_shape: T::SHAPE,
            id,
            label,
            format,
        }
    }

    fn contracts() -> Result<&'static HashMap<&'static Shape, Vec<&'static Self>>> {
        static CONTRACTS: LazyLock<Result<HashMap<&Shape, Vec<&RegisteredValuePresentation>>>> =
            LazyLock::new(|| {
                let mut map: HashMap<&'static Shape, Vec<&'static RegisteredValuePresentation>> =
                    HashMap::new();
                for entry in registered_contracts::<RegisteredValuePresentation>() {
                    let (thing, presentation): (&Thing, &RegisteredValuePresentation) = entry?;
                    ensure!(
                        thing.shape.is_shape(presentation.subject_shape),
                        "value presentation '{}' binds {}, but its contract targets {thing}",
                        presentation.id,
                        describe_shape(presentation.subject_shape),
                    );
                    ensure!(
                        !presentation.id.trim().is_empty(),
                        "value presentation for {thing} must have a non-empty id"
                    );
                    ensure!(
                        !presentation.label.trim().is_empty(),
                        "value presentation '{}' for {thing} must have a non-empty label",
                        presentation.id,
                    );
                    let list = map.entry(thing.shape).or_default();
                    ensure!(
                        !list.iter().any(|existing| existing.id == presentation.id),
                        "duplicate value presentation id '{}' for {thing}",
                        presentation.id,
                    );
                    list.push(presentation);
                }
                for list in map.values_mut() {
                    list.sort_by_key(|entry| (entry.label, entry.id));
                }
                Ok(map)
            });
        CONTRACTS.as_ref().map_err(|error| eyre!("{error:#}"))
    }

    /// Return all registered custom presentations for `shape`, ordered deterministically by label.
    pub fn for_shape(shape: &'static Shape) -> Result<&'static [&'static Self]> {
        Ok(Self::contracts()?.get(shape).map_or(&[][..], Vec::as_slice))
    }

    /// Look up a single registered custom presentation for `(shape, id)`.
    pub fn find(shape: &'static Shape, id: &str) -> Result<Option<&'static Self>> {
        Ok(Self::for_shape(shape)?
            .iter()
            .copied()
            .find(|entry| entry.id == id))
    }

    /// Format a reflected `value` using this presentation contract.
    #[must_use]
    pub fn format_peek(&self, value: Peek<'_, 'static>, now: Timestamp) -> Option<String> {
        if !value.shape().is_shape(self.subject_shape) {
            return None;
        }
        (self.format)(value, now)
    }
}

/// Register a named custom presentation for a Facet `Thing` in `cloud_terrastodon_registry`.
#[macro_export]
macro_rules! register_value_presentation {
    ($subject:ty, $id:expr, $label:expr, $formatter:expr $(,)?) => {
        const _: () = {
            fn format_value(
                peek: $crate::__facet_reflect::Peek<'_, 'static>,
                now: $crate::__jiff::Timestamp,
            ) -> ::core::option::Option<::std::string::String> {
                let value = peek.get::<$subject>().ok()?;
                let formatter: fn(
                    &$subject,
                    $crate::__jiff::Timestamp,
                ) -> ::core::option::Option<::std::string::String> = $formatter;
                formatter(value, now)
            }

            #[$crate::__linkme::distributed_slice($crate::CONTRACT_REGISTRATION_POINTS)]
            #[linkme(crate = $crate::__linkme)]
            static VALUE_PRESENTATION: $crate::ContractRegistration =
                $crate::ContractRegistration::of::<$subject, _>(
                    &$crate::RegisteredValuePresentation::new::<$subject>(
                        $id,
                        $label,
                        format_value,
                    ),
                    $crate::RegistrationSite::new(::core::file!(), ::core::line!()),
                );
        };
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::register_thing;

    #[derive(Clone, Debug, Facet)]
    struct SampleMetric {
        name: String,
        milliseconds: u64,
    }

    register_thing!(SampleMetric);
    register_value_presentation!(
        SampleMetric,
        "sample.metric.seconds",
        "Seconds",
        |metric, _now| Some(format!("{:.2}s", metric.milliseconds as f64 / 1000.0)),
    );

    #[test]
    fn registered_presentation_discovers_by_shape_and_formats_value() -> Result<()> {
        let entries = RegisteredValuePresentation::for_shape(SampleMetric::SHAPE)?;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "sample.metric.seconds");
        assert_eq!(entries[0].label, "Seconds");

        let found =
            RegisteredValuePresentation::find(SampleMetric::SHAPE, "sample.metric.seconds")?
                .expect("registered presentation");
        let sample = SampleMetric {
            name: "latency".to_owned(),
            milliseconds: 1_250,
        };
        assert_eq!(
            found.format_peek(Peek::new(&sample), Timestamp::UNIX_EPOCH),
            Some("1.25s".to_owned())
        );
        assert!(RegisteredValuePresentation::find(SampleMetric::SHAPE, "unknown")?.is_none());
        Ok(())
    }
}
