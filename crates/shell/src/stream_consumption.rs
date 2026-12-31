use crate::pipeline_behavior::PipelineBehavior;
use crate::stream_input_state::StreamInputState;
use cloud_terrastodon_execution::ResourceCapabilityRight;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ResourceKind;

/// How a stage consumes a live input. Planning and execution must agree on
/// which stages preserve the producer and which actually open a cursor.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StreamConsumption {
    Forward,
    /// The last forwarding command owns the drain of any earlier lazy transforms.
    Finish,
    Control,
    Queue,
    Drain,
    Bind,
    StreamInput,
    FileRead,
    FileWrite {
        truncate: bool,
    },
}

impl StreamConsumption {
    pub(crate) fn plan(
        behavior: PipelineBehavior<'_>,
        state: StreamInputState,
        last: bool,
    ) -> Self {
        use PipelineBehavior as B;
        match behavior {
            B::Forward(_) if last && state != StreamInputState::Source => Self::Finish,
            B::Forward(_) | B::Scope => Self::Forward,
            B::FileRead => Self::FileRead,
            B::FileWrite { truncate } => Self::FileWrite { truncate },
            B::Cancel if state == StreamInputState::Source => Self::Control,
            B::Snapshot | B::Branch | B::Load(_) | B::Replace
                if state == StreamInputState::Source =>
            {
                Self::Forward
            }
            B::Snapshot => Self::Queue,
            B::MapRows | B::Project(_) | B::FilterRows if state != StreamInputState::Saving => {
                Self::Queue
            }
            // A method needs the materialized receiver type before admission.
            B::Call | B::Bind | B::Cancel => Self::Bind,
            B::StreamInput => Self::StreamInput,
            _ => Self::Drain,
        }
    }

    pub(crate) fn require(self, resource: &mut ResourceDescriptor) {
        use ResourceCapabilityRight::Control;
        use ResourceCapabilityRight::Read;
        use ResourceCapabilityRight::Subscribe;
        if resource.kind == ResourceKind::LiveStreamHandle {
            resource.required_rights = match self {
                Self::FileRead | Self::FileWrite { .. } | Self::Forward => vec![Read],
                Self::Control => vec![Control],
                Self::Queue | Self::Finish | Self::Drain | Self::Bind | Self::StreamInput => {
                    vec![Read, Subscribe]
                }
            };
        } else if resource.kind == ResourceKind::LiveFileHandle {
            resource.required_rights = match self {
                Self::FileRead => vec![Read],
                Self::FileWrite { truncate } => vec![crate::write_command::WriteCommand::right(
                    truncate,
                    &resource.rights,
                )],
                _ => resource.required_rights.clone(),
            };
        }
    }
}
