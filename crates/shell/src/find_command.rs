use crate::AgentShellCommand;
use crate::shell_row_selection::ShellRowSelection;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;
use facet_value::peek_to_value;
use teamy_cancellation::CancellationScope;

#[derive(Clone, Facet)]
pub struct FindCommand {
    /// Literal text to find in a line or a row.
    #[facet(figue::positional)]
    pub text: String,
    /// Match uppercase and lowercase letters exactly.
    #[facet(figue::named, default)]
    pub case_sensitive: bool,
}

impl FindCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, format!("{} {:?}", command.name, self.text), false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let input = input.ok_or_else(|| eyre!("find requires pipeline input"))?;
        ensure!(!self.text.is_empty(), "provide text to find");
        let needle = self.text.to_lowercase();
        let matches = |text: &str| {
            if self.case_sensitive {
                text.contains(&self.text)
            } else {
                text.to_lowercase().contains(&needle)
            }
        };
        if let Some(value) = input.peek_facet().map(|v| v.innermost_peek())
            && let Some(text) = value
                .as_str()
                .or_else(|| value.get::<Value>().ok()?.as_string().map(|s| s.as_str()))
        {
            let mut found = Vec::new();
            for line in text.lines() {
                scope.bail_if_cancelled()?;
                if matches(line) {
                    found.push(line.to_owned());
                }
            }
            return Ok(CliOutput::facet(found));
        }
        if input
            .peek_facet_rows()
            .is_some_and(|rows| rows.get::<Vec<String>>().is_ok())
        {
            return input.project_facet_rows(|rows| {
                let mut found = Vec::new();
                for text in rows.get::<Vec<String>>()? {
                    scope.bail_if_cancelled()?;
                    if matches(text) {
                        found.push(text.clone());
                    }
                }
                Ok(found)
            });
        }
        ShellRowSelection::project(input, scope, |rows| {
            let mut found = Vec::new();
            let mut positions = Vec::new();
            let mut check = |index: usize, row: Value| -> Result<()> {
                scope.bail_if_cancelled()?;
                let hit = if let Some(text) = row.as_string() {
                    matches(text.as_str())
                } else {
                    matches(&facet_json::to_string(&row)?)
                };
                if hit {
                    positions.push(index);
                    found.push(row);
                }
                Ok(())
            };
            let rows = rows.innermost_peek();
            if let Ok(value) = rows.get::<Value>()
                && let Some(items) = value.as_array()
            {
                for (index, row) in items.iter().enumerate() {
                    check(index, row.clone())?;
                }
            } else {
                for (index, row) in rows
                    .into_list_like()
                    .map_err(|_| eyre!("find requires text or a list of rows"))?
                    .iter()
                    .enumerate()
                {
                    check(index, peek_to_value(row)?)?;
                }
            }
            Ok((positions, found))
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(FindCommand, effects = []);
