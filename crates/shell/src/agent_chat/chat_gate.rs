use facet::Facet;
#[derive(Clone, Debug, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum ChatGate {
    Unreviewed,
    Pending { revision: u64 },
    Allowed,
    Approved,
    Denied,
}
