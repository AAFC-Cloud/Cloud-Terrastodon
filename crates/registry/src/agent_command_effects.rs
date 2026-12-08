use crate::Effect;
use crate::FunctionDescriptor;

/// The source of the effects shown before a shell command's arguments are bound.
pub enum AgentCommandEffects {
    Declared {
        local_effects: &'static [Effect],
        requests: &'static [&'static FunctionDescriptor],
    },
    Invocation(fn() -> &'static [Effect]),
}

impl AgentCommandEffects {
    pub(super) fn iter(&self) -> impl Iterator<Item = Effect> + '_ {
        let (local_effects, requests) = match self {
            Self::Declared {
                local_effects,
                requests,
            } => (*local_effects, *requests),
            Self::Invocation(effects) => (effects(), &[][..]),
        };
        local_effects.iter().copied().chain(
            requests
                .iter()
                .flat_map(|request| request.effects().iter().copied()),
        )
    }
}
