use eyre::Context;
use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use jiff::Span;

/// Facet serialization proxy for optional non-negative [`jiff::Span`] values
/// encoded as ISO 8601 duration strings (for example, `"PT8H"` or `"P7D"`).
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(transparent)]
pub struct OptionalJiffSpanProxy(Option<String>);

impl TryFrom<OptionalJiffSpanProxy> for Option<Span> {
    type Error = Report;

    fn try_from(value: OptionalJiffSpanProxy) -> Result<Self> {
        value
            .0
            .map(|raw| {
                let span: Span = raw
                    .parse()
                    .wrap_err_with(|| format!("invalid ISO 8601 grant timespan `{raw}`"))?;
                ensure!(
                    !span.is_negative(),
                    "grant timespan cannot be negative: `{raw}`"
                );
                eyre::Ok(span)
            })
            .transpose()
    }
}

impl From<&Option<Span>> for OptionalJiffSpanProxy {
    fn from(value: &Option<Span>) -> Self {
        Self(value.as_ref().map(ToString::to_string))
    }
}

#[cfg(test)]
mod tests {
    use super::OptionalJiffSpanProxy;
    use eyre::Result;
    use facet::Facet;
    use jiff::Span;
    use jiff::ToSpan;

    #[derive(Debug, Facet)]
    struct SpanFixture {
        #[facet(default, opaque, proxy = OptionalJiffSpanProxy)]
        span: Option<Span>,
    }

    #[test]
    fn round_trips_hours_days_and_none() -> Result<()> {
        for (raw, expected) in [
            (Some("PT8H".to_owned()), Some(8.hours())),
            (Some("P7D".to_owned()), Some(7.days())),
            (None, None),
        ] {
            let decoded = Option::<Span>::try_from(OptionalJiffSpanProxy(raw.clone()))?;
            assert_eq!(decoded.map(Span::fieldwise), expected.map(Span::fieldwise));

            let reencoded = OptionalJiffSpanProxy::from(&decoded);
            assert_eq!(reencoded, OptionalJiffSpanProxy(raw));

            let fixture = SpanFixture { span: expected };
            let json = facet_json::to_string(&fixture)?;
            let round_tripped: SpanFixture = facet_json::from_str(&json)?;
            assert_eq!(
                round_tripped.span.map(Span::fieldwise),
                expected.map(Span::fieldwise)
            );
        }

        let omitted: SpanFixture = facet_json::from_str("{}")?;
        assert!(omitted.span.is_none());
        Ok(())
    }

    #[test]
    fn rejects_negative_and_malformed_spans() {
        let negative = Option::<Span>::try_from(OptionalJiffSpanProxy(Some("-PT1H".to_owned())));
        assert!(negative.is_err());

        let malformed =
            Option::<Span>::try_from(OptionalJiffSpanProxy(Some("not-a-span".to_owned())));
        assert!(malformed.is_err());

        assert!(facet_json::from_str::<SpanFixture>(r#"{"span":"-PT1H"}"#).is_err());
    }
}
