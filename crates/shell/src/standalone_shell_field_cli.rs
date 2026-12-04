use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::ArbitraryJson;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItem;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet_reflect::HasFields;
use facet_reflect::Peek;
use facet_value::Value;
use facet_value::peek_to_value;
use teamy_cancellation::CancellationScope;

/// Extract one record field, including a field from a flattened property bag.
#[derive(Facet)]
pub struct StandaloneShellFieldArgs {
    /// Field name, such as a work item field reference name.
    #[facet(figue::positional)]
    pub key: String,
}

impl StandaloneShellFieldArgs {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        ensure!(!self.key.is_empty(), "field requires a name");
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, format!("{} {:?}", command.name, self.key), false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let Some(input) = input else {
            bail!("field requires a record from a previous command");
        };
        input.project_facet(|value| self.read_field(value.innermost_peek(), scope))
    }

    fn read_field(&self, value: Peek<'_, 'static>, scope: &CancellationScope) -> Result<Value> {
        // Look in an Azure DevOps work item's fields using its wire reference names.
        if let Ok(item) = value.get::<AzureDevOpsWorkItem>()
            && let Some(field) = item.fields.field(&self.key)?
        {
            return facet_json::from_str(field.as_ref())
                .wrap_err_with(|| format!("reading work item {} field {:?}", item.id, self.key));
        }
        if let Ok(dynamic) = value.get::<Value>()
            && let Some(field) = dynamic.as_object().and_then(|object| object.get(&self.key))
        {
            return Ok(field.clone());
        }
        if let Ok(record) = value.into_struct() {
            for (field, child) in record.fields_for_serialize() {
                scope.bail_if_cancelled()?;
                if field.effective_name() == self.key
                    && field.field.is_none_or(|field| !field.is_sensitive())
                {
                    return Self::project_field(child);
                }
            }
        }
        if let Ok(map) = value.into_map() {
            for (key, child) in map.iter() {
                scope.bail_if_cancelled()?;
                if key.innermost_peek().as_str() == Some(self.key.as_str()) {
                    return Self::project_field(child);
                }
            }
        }
        bail!("no selectable field {:?} on {}", self.key, value.shape());
    }

    fn project_field(child: Peek<'_, 'static>) -> Result<Value> {
        if let Ok(raw) = child.get::<ArbitraryJson>() {
            facet_json::from_str(raw.as_ref()).wrap_err("reading the property value")
        } else {
            peek_to_value(child).wrap_err("projecting the selected field")
        }
    }
}

cloud_terrastodon_registry::register_agent_command!(
    StandaloneShellFieldArgs,
    ask_by_default: false,
    effects = [],
);
