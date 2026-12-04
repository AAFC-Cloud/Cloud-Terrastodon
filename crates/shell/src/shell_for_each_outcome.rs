use facet::Facet;
use facet_value::Value;

/// Input and result of one invocation in an iteration that keeps errors.
#[derive(Facet)]
pub(crate) struct ShellForEachOutcome {
    pub input: Value,
    pub output: Option<Value>,
    pub error: Option<String>,
}
