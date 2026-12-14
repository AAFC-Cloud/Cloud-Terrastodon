use facet::Facet;

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum WindowReply {
    Text(String),
    Png(Vec<u8>),
    Error(String),
    Events(Vec<crate::WindowEvent>),
}
