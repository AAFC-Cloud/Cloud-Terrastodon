use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;

/// Text can arrive directly from a command or as a materialized field.
pub(crate) fn project_text<T: Facet<'static> + Send + Sync + 'static>(
    input: Option<CliOutput>,
    command: &str,
    project: impl FnOnce(&str) -> Result<T>,
) -> Result<CliOutput> {
    let input = input.ok_or_else(|| eyre!("{command} requires text from a previous command"))?;
    input.project_facet(|value| {
        let value = value.innermost_peek();
        let text = value
            .as_str()
            .or_else(|| value.get::<Value>().ok()?.as_string().map(|s| s.as_str()))
            .ok_or_else(|| eyre!("{command} requires text, found {}", value.shape()))?;
        project(text)
    })
}
