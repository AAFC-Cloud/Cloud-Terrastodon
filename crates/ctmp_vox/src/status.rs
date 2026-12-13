#[derive(Debug, Clone, PartialEq, Eq, facet::Facet)]
pub struct Status {
    pub ready: bool,
    pub pid: u32,
    pub calls: u32,
}
