use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;
use facet_value::peek_to_value;
use teamy_cancellation::CancellationScope;

/// Find a named enum variant in a collection and return its payloads.
#[derive(Facet)]
pub struct StandaloneShellWhereVariantArgs {
    /// Variant name, matched case-insensitively.
    #[facet(figue::positional)]
    pub variant: String,
}

impl StandaloneShellWhereVariantArgs {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        ensure!(
            !self.variant.is_empty(),
            "where-variant requires a variant name"
        );
        let command = AgentShellCommand::for_args(self)?;
        Ok((
            command,
            format!("{} {:?}", command.name, self.variant),
            false,
        ))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let Some(input) = input else {
            bail!("where-variant requires a list from a previous command");
        };
        input.project_facet_rows(|value| {
            let rows = value
                .innermost_peek()
                .into_list_like()
                .wrap_err("where-variant requires a list of enum values")?;
            let mut payloads: Vec<Value> = Vec::new();
            for row in rows.iter() {
                scope.bail_if_cancelled()?;
                let enumeration = row
                    .innermost_peek()
                    .into_enum()
                    .wrap_err("where-variant requires a list of enum values")?;
                let variant = enumeration.active_variant()?;
                if variant.name.eq_ignore_ascii_case(&self.variant)
                    || variant.effective_name().eq_ignore_ascii_case(&self.variant)
                {
                    let [field] = variant.data.fields else {
                        bail!(
                            "where-variant requires one payload field on {}",
                            variant.name
                        );
                    };
                    ensure!(!field.is_sensitive(), "the variant payload is sensitive");
                    let payload = enumeration.field(0)?.ok_or_else(|| {
                        eyre!("missing where-variant payload for {}", variant.name)
                    })?;
                    payloads
                        .push(peek_to_value(payload).wrap_err("projecting the variant payload")?);
                }
            }
            Ok(payloads)
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(
    StandaloneShellWhereVariantArgs,
    ask_by_default: false,
    effects = [],
);
