use facet::Facet;
#[derive(Facet)]
pub(crate) struct JobSummary {
    pub cell_run: Option<String>,
    pub batches: usize,
    pub job: String,
    pub stream: String,
    pub command: String,
    pub state: String,
    pub items: usize,
}
