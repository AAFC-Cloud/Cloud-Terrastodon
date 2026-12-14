use std::fmt::Debug;
use tracing::Event;
use tracing::Level;
use tracing::Metadata;
use tracing::Subscriber;
use tracing::field::Field;
use tracing_subscriber::layer::Context;
use tracing_subscriber::layer::Filter;

/// Keep the complete diagnostics in file logs. The bounded UI history also
/// skips repeated failures to serialize defaults for indirect types.
pub(crate) enum FigueDefaultExtractionFilter {
    Terminal,
    History,
}

impl<S: Subscriber> Filter<S> for FigueDefaultExtractionFilter {
    fn enabled(&self, _metadata: &Metadata<'_>, _context: &Context<'_, S>) -> bool {
        true
    }

    fn event_enabled(&self, event: &Event<'_>, _context: &Context<'_, S>) -> bool {
        let metadata = event.metadata();
        if metadata.target() != "figue::schema::from_schema" || *metadata.level() != Level::DEBUG {
            return true;
        }

        let mut suppressed = false;
        event.record(&mut |field: &Field, value: &dyn Debug| {
            if field.name() == "message" {
                suppressed = match format!("{value:?}").as_str() {
                    "extract_field_default: successfully extracted default" => true,
                    "extract_field_default: failed to serialize default" => {
                        matches!(self, Self::History)
                    }
                    _ => false,
                };
            }
        });
        !suppressed
    }
}
