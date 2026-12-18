use crate::job_watch_command::JobWatchCommand;
use facet::Facet;

pub(crate) enum JobQuery<'a> {
    List,
    Job { id: &'a str },
    Stream { id: &'a str },
    Watch(&'a JobWatchCommand),
    Pause { id: &'a str },
    Resume { id: &'a str },
}

impl JobQuery<'_> {
    pub(crate) fn shape(&self) -> crate::ShellPipelineShape {
        use crate::job_summary::JobSummary;
        match self {
            Self::List => crate::ShellPipelineShape::List(JobSummary::SHAPE),
            Self::Watch(_) => crate::ShellPipelineShape::List(crate::JobEvent::SHAPE),
            _ => crate::ShellPipelineShape::reflected(JobSummary::SHAPE),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::CloudTerrastodonShellExpression;
    use crate::ShellVariables;

    #[test]
    fn stream_inspection_registers_each_leaf_for_review() -> eyre::Result<()> {
        let variables = ShellVariables::default();
        for source in ["job list", "stream list", "job show abc", "stream show abc"] {
            let stages = source
                .parse::<CloudTerrastodonShellExpression>()?
                .review_notebook_with_variables(&variables)?
                .expect("inspection requires a registered stage");
            assert_eq!(stages.len(), 1, "{source}");
            if source.ends_with("abc") {
                // Positional arguments live in the parsed payload. The flags map
                // only contains arguments with long names.
                let payload = stages[0]
                    .canonical_arguments
                    .as_ref()
                    .expect("show requires a canonical ID");
                assert_eq!(payload.to_json_string()?, r#"{"id":"abc"}"#, "{source}");
            }
        }
        Ok(())
    }
}
