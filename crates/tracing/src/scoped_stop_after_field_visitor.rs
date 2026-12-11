use std::fmt::Debug;
use tracing::field::Field;
use tracing::field::Visit;

/// Extracts the `stop_after_id` span field and event `message` field for scoped stop-after matching.
#[derive(Default)]
pub(crate) struct ScopedStopAfterFieldVisitor {
    pub stop_after_id: Option<u64>,
    pub message: Option<String>,
}

impl Visit for ScopedStopAfterFieldVisitor {
    fn record_u64(&mut self, field: &Field, value: u64) {
        if field.name() == "stop_after_id" {
            self.stop_after_id = Some(value);
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "message" {
            self.message = Some(format!("{value:?}").trim_matches('"').to_owned());
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = Some(value.to_owned());
        }
    }
}
