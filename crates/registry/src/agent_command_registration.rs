use facet::Facet;
use facet::Shape;
use linkme::distributed_slice;

/// Explicitly admits a CLI leaf's argument type for agent command review.
///
/// Service request registrations do not confer agent access. The shell must also
/// support preparing and invoking the registered CLI leaf.
pub struct AgentCommandRegistration {
    pub shape: &'static Shape,
    /// Whether the user can change the command's approval rule from asking each time.
    pub configurable: bool,
}

impl AgentCommandRegistration {
    #[doc(hidden)]
    pub const fn of<T: Facet<'static>>(configurable: bool) -> Self {
        Self {
            shape: T::SHAPE,
            configurable,
        }
    }

    /// Find the unique approval registration for an argument shape.
    pub fn for_shape(shape: &Shape) -> Option<&'static Self> {
        let mut matches = AGENT_COMMAND_REGISTRATIONS
            .iter()
            .filter(|entry| entry.shape.is_shape(shape));
        let registration = matches.next()?;
        matches.next().is_none().then_some(registration)
    }
}

#[distributed_slice]
pub static AGENT_COMMAND_REGISTRATIONS: [AgentCommandRegistration];

/// Register a supported CLI leaf for agent command review.
#[macro_export]
macro_rules! register_agent_command {
    ($command:ty, configurable: $configurable:expr $(,)?) => {
        const _: () = {
            #[$crate::distributed_slice($crate::AGENT_COMMAND_REGISTRATIONS)]
            static REGISTERED_AGENT_COMMAND: $crate::AgentCommandRegistration =
                $crate::AgentCommandRegistration::of::<$command>($configurable);
        };
    };
}
