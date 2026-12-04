use std::fmt::Debug;
use tracing::Event;
use tracing::Level;
use tracing::Subscriber;
use tracing::field::Field;
use tracing_subscriber::layer::Context;
use tracing_subscriber::layer::Layer;

/// An image or file clipboard is normally missing the text format egui-winit probes.
pub(crate) struct EguiClipboardFilter;

impl<S: Subscriber> Layer<S> for EguiClipboardFilter {
    fn event_enabled(&self, event: &Event<'_>, _context: Context<'_, S>) -> bool {
        let metadata = event.metadata();
        if *metadata.level() != Level::ERROR {
            return true;
        }
        let mut from_egui_clipboard = metadata.target() == "egui_winit::clipboard";
        if !from_egui_clipboard && metadata.fields().field("log.target").is_none() {
            return true;
        }
        let mut missing_text = false;
        event.record(&mut |field: &Field, value: &dyn Debug| match field.name() {
            "log.target" => from_egui_clipboard |= format!("{value:?}") == "\"egui_winit::clipboard\"",
            "message" => {
                missing_text = format!("{value:?}")
                    == "arboard paste error: The clipboard contents were not available in the requested format or the clipboard is empty.";
            }
            _ => {}
        });
        !(from_egui_clipboard && missing_text)
    }
}
