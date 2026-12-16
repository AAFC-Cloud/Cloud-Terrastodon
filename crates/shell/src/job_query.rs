use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use eyre::{Result, eyre};
use facet::Facet;

pub(crate) enum JobQuery<'a> {
    List,
    Show { id: &'a str },
    Watch,
}

impl JobQuery<'_> {
    pub(crate) fn shape(&self) -> crate::ShellPipelineShape {
        use crate::job_summary::JobSummary;
        match self {
            Self::List => crate::ShellPipelineShape::List(JobSummary::SHAPE),
            Self::Show { .. } => crate::ShellPipelineShape::reflected(JobSummary::SHAPE),
            Self::Watch => crate::ShellPipelineShape::List(crate::JobEvent::SHAPE),
        }
    }

    pub(crate) fn inspect(
        self,
        variables: Option<&ShellVariables>,
        jobs: bool,
    ) -> Result<CliOutput> {
        if matches!(&self, Self::Watch) {
            eyre::bail!("job watch requires asynchronous stream access");
        }
        let workspace = variables.ok_or_else(|| eyre!("inspection requires a shell workspace"))?;
        let streams = workspace
            .streams
            .lock()
            .map_err(|_| eyre!("stream index unavailable"))?;
        let mut provenance = cloud_terrastodon_execution::ValueProvenance::new();
        let mut rows = Vec::new();
        for stream in streams.iter().filter_map(|entry| entry.upgrade()) {
            let job = stream.job.to_string();
            let id = stream.history.id().to_string();
            if let Self::Show { id: query } = self
                && query != if jobs { job.as_str() } else { id.as_str() }
            {
                continue;
            }
            rows.push(crate::job_summary::JobSummary {
                cell_run: stream.run_id.clone(),
                batches: stream.history.batches().len(),
                job,
                stream: id,
                command: stream.command.clone(),
                state: stream.status().to_owned(),
                items: stream.history.len(),
            });
            provenance = provenance.join(&stream.provenance());
        }
        if matches!(self, Self::Show { .. }) {
            return rows
                .pop()
                .map(|row| CliOutput::facet(row).with_provenance(provenance))
                .ok_or_else(|| eyre!("no matching entry in this session"));
        }
        Ok(CliOutput::facet(rows).with_provenance(provenance))
    }
}

#[cfg(test)]
mod tests {
    use crate::{CloudTerrastodonShellExpression, ShellVariables};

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
