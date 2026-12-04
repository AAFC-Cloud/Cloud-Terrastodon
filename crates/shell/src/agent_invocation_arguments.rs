use facet::Facet;
use facet_reflect::Peek;
use facet_value::VObject;
use facet_value::peek_to_value;
use facet_value::to_value;
use figue::ConfigValue;

/// The typed values of explicitly supplied CLI arguments, with source locations removed.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct AgentInvocationArguments(#[facet(opaque)] VObject);

impl AgentInvocationArguments {
    pub(crate) fn reflect<'cli>(
        arguments: Option<Peek<'_, 'static>>,
        explicit_fields: impl Iterator<Item = (&'cli String, &'cli ConfigValue)>,
    ) -> Option<Self> {
        let arguments = arguments.and_then(|value| value.into_struct().ok());
        let mut fields = VObject::new();
        for (name, source) in explicit_fields {
            let field = arguments.and_then(|record| record.field_by_name(name).ok());
            let value = match source {
                ConfigValue::Object(object) => Self::reflect(field, object.value.iter())?.0.into(),
                _ => field
                    .and_then(|field| peek_to_value(field).ok())
                    .or_else(|| to_value(source).ok())?,
            };
            fields.insert(name.as_str(), value);
        }
        Some(Self(fields))
    }
}
