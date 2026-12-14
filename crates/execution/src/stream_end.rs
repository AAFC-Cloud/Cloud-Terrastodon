/// A closed producer's outcome, independent of any errors in its data.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StreamEnd {
    Completed,
    Cancelled,
    Failed(String),
}
