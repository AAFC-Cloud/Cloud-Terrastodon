use crate::AgentCommandEffects;
use crate::Effect;
use crate::FunctionDescriptor;
use facet::Facet;
use facet::Shape;
use linkme::distributed_slice;

/// Explicitly admits a CLI leaf's argument type for agent command review.
///
/// Service request registrations do not confer agent access. The shell must also
/// support preparing and invoking the registered CLI leaf.
pub struct AgentCommandRegistration {
    pub shape: &'static Shape,
    /// CLI output schema when it can be determined before binding arguments.
    pub output_shape: Option<&'static Shape>,
    /// Whether this command publishes rows before completion. Row templates
    /// need this contract even before their arguments have been bound.
    pub streams_rows: bool,
    /// Can a finite, read-only invocation be used in a refreshable page?
    pub page_eligible: bool,
    /// Whether this command asks for approval in the absence of a user override.
    pub ask_by_default: bool,
    /// The effects possible before the command's arguments are known.
    pub effects: AgentCommandEffects,
    /// Usage shown when particular arguments make this command read-only.
    pub read_only_usage: Option<&'static str>,
}

impl AgentCommandRegistration {
    #[doc(hidden)]
    pub const fn of<T: Facet<'static>>(
        ask_by_default: bool,
        local_effects: &'static [Effect],
        requests: &'static [&'static FunctionDescriptor],
        output_shape: Option<&'static Shape>,
    ) -> Self {
        Self {
            shape: T::SHAPE,
            output_shape,
            streams_rows: false,
            page_eligible: true,
            ask_by_default,
            effects: AgentCommandEffects::Declared {
                local_effects,
                requests,
            },
            read_only_usage: None,
        }
    }

    #[doc(hidden)]
    pub const fn with_read_only_usage(mut self, usage: Option<&'static str>) -> Self {
        self.read_only_usage = usage;
        self
    }

    #[doc(hidden)]
    pub const fn with_row_streaming(mut self, streams_rows: bool) -> Self {
        self.streams_rows = streams_rows;
        self
    }

    #[doc(hidden)]
    pub const fn with_page_eligibility(mut self, eligible: bool) -> Self {
        self.page_eligible = eligible;
        self
    }

    /// Include effects of both the registered requests and the command's local work.
    pub fn effects(&self) -> impl Iterator<Item = Effect> + '_ {
        self.effects.iter()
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

/// Register a supported CLI leaf for agent command review. Declare local
/// effects explicitly. Link each service request to its own registration.
/// Declare row streams and any additional page restrictions here so that
/// a command's aliases and row templates share the same contract.
#[macro_export]
macro_rules! register_agent_command {
    (
        $command:ty,
        ask_by_default: $ask_by_default:expr,
        requests = [$($request:ty),+ $(,)?]
        $($metadata:tt)*
    ) => {
        $crate::register_agent_command!(
            $command,
            ask_by_default: $ask_by_default,
            effects = [],
            requests = [$($request),+]
            $($metadata)*
        );
    };
    (
        $command:ty,
        ask_by_default: $ask_by_default:expr,
        effects = [$($effect:ident),* $(,)?]
        $(, requests = [$($request:ty),* $(,)?])?
        $(, output_shape = $output_shape:expr)?
        $(, read_only_usage = $usage:expr)?
        $(, streams_rows = $streams:expr)?
        $(, page_eligible = $eligible:expr)?
        $(,)?
    ) => {
        const _: () = {
            #[$crate::distributed_slice($crate::AGENT_COMMAND_REGISTRATIONS)]
            static REGISTERED_AGENT_COMMAND: $crate::AgentCommandRegistration =
                $crate::AgentCommandRegistration::of::<$command>(
                    $ask_by_default,
                    &[$($crate::Effect::$effect),*],
                    &[$($(<$request>::REGISTERED_EXECUTABLE_REQUEST.descriptor()),*)?],
                    $crate::register_agent_command!(@output_shape $($output_shape)?),
                )
                .with_read_only_usage($crate::register_agent_command!(@option $($usage)?))
                $(.with_row_streaming($streams))?
                $(.with_page_eligibility($eligible))?;
        };
    };
    (@output_shape) => { None };
    (@output_shape $shape:expr) => { Some($shape) };
    (@option) => { None };
    (@option $value:expr) => { Some($value) };
}
