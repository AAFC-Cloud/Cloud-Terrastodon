use facet::Facet;

/// One frame of a command's captured span trace, innermost first.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct CommandErrorSpan {
    pub name: String,
    pub target: String,
    pub fields: String,
    pub file: Option<String>,
    pub line: Option<u32>,
}
