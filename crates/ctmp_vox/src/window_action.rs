use facet::Facet;

/// Only structured GUI requests cross this boundary. Paths and shell
/// expressions are never evaluated by the listening window.
#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum WindowAction {
    Ping,
    Navigate {
        page: String,
        current: bool,
    },
    Move {
        x: i32,
        y: i32,
    },
    Capture {
        region: Option<[u32; 4]>,
    },
    Chats,
    Notebook {
        request: String,
    },
    History {
        id: String,
        context: bool,
        copy: bool,
    },
    /// Read retained window changes after a sequence cursor.
    Events {
        after: u64,
    },
}
