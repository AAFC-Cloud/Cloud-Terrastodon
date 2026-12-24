use crate::reflected_table_column::ReflectedTableColumn;
use jiff::Timestamp;

/// Display metadata stays separate from the Facet payload passed to later stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamArrival {
    pub ordinal: usize,
    pub received_at: Timestamp,
}

impl StreamArrival {
    pub const ORDINAL: &str = "@stream.ordinal";
    pub const RECEIVED: &str = "@stream.received_at";

    pub fn prepend_columns<O>(columns: &mut Vec<ReflectedTableColumn<O>>, arrivals: &[Self]) {
        if !arrivals.is_empty() {
            columns.splice(
                ..0,
                [
                    ReflectedTableColumn::new("Ordinal", Self::ORDINAL)
                        .with_width(80.0)
                        .with_header_hint("Delivery order in the original stream, starting at 1"),
                    ReflectedTableColumn::new("Received", Self::RECEIVED)
                        .with_width(220.0)
                        .with_header_hint(
                            "Time the host received the item. Rows in one batch share a timestamp.",
                        ),
                ],
            );
        }
    }
}
