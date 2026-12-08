use cloud_terrastodon_auth_types::AgentDefaultRules;
use cloud_terrastodon_registry::Thing;
use cloud_terrastodon_registry::registered_contracts;
use eyre::Result;
use eyre::eyre;
use facet_reflect::HasFields;
use facet_reflect::Peek;
use std::sync::LazyLock;

/// A shipped rule on a reflected argument record, registered on its Thing.
pub struct AgentArgumentRule {
    pub check: fn(AgentDefaultRules, Peek<'_, '_>) -> Result<()>,
}

impl AgentArgumentRule {
    pub(crate) fn evaluate(defaults: AgentDefaultRules, arguments: Peek<'_, '_>) -> Result<()> {
        static RULES: LazyLock<Result<Vec<(&Thing, &AgentArgumentRule)>>> =
            LazyLock::new(|| registered_contracts::<AgentArgumentRule>().collect());
        let rules = RULES.as_ref().map_err(|error| eyre!("{error:#}"))?;
        Self::check_fields(rules, defaults, arguments)
    }

    fn check_fields(
        rules: &[(&Thing, &Self)],
        defaults: AgentDefaultRules,
        arguments: Peek<'_, '_>,
    ) -> Result<()> {
        for (thing, rule) in rules {
            if thing.shape.is_shape(arguments.shape()) {
                (rule.check)(defaults, arguments)?;
            }
        }
        if let Ok(record) = arguments.into_struct() {
            for (_, value) in record.fields() {
                Self::check_fields(rules, defaults, value)?;
            }
        } else if let Ok(option) = arguments.into_option() {
            if let Some(value) = option.value() {
                Self::check_fields(rules, defaults, value)?;
            }
        } else if let Ok(enumeration) = arguments.into_enum() {
            for (_, value) in enumeration.fields() {
                Self::check_fields(rules, defaults, value)?;
            }
        }
        Ok(())
    }
}
