use crate::AgentShellCommand;
use crate::shell_row_value_expression::ShellRowValueExpression;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthSource;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountAlias;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_azure::AzureTenantAlias;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantId;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Def;
use facet::Shape;
use facet_reflect::Peek;
use facet_value::Value;
use std::collections::HashSet;

/// Binds a reflected record to the fixed named flags of a shell command.
pub(crate) struct ShellSplat;

impl ShellSplat {
    pub(crate) fn bind(
        value: Peek<'_, 'static>,
        command: &AgentShellCommand,
    ) -> Result<Vec<String>> {
        let record = Self::present(value)
            .ok_or_else(|| eyre!("splat requires a populated record"))?
            .into_struct()
            .wrap_err("splat requires a typed record")?;
        let arguments: Vec<_> = command
            .named_argument_shapes()
            .map(|(name, shape)| (name, Self::parameter_type(shape)))
            .collect();
        let mut used = HashSet::new();
        let mut tokens = Vec::new();
        for (index, field) in record.ty().fields.iter().enumerate() {
            if field.should_skip_serializing_unconditional() {
                continue;
            }
            ensure!(
                !field.is_sensitive(),
                "cannot splat sensitive field {:?}",
                field.effective_name()
            );
            let Some(value) = Self::present(record.field(index)?) else {
                continue;
            };
            let candidates: Vec<_> = arguments
                .iter()
                .copied()
                .filter(|(_, target)| Self::is_compatible(value.shape(), target))
                .collect();
            let (flag, target) = match candidates.as_slice() {
                [(flag, target)] => (*flag, *target),
                [] => {
                    bail!(
                        "splat field {:?} ({}) does not match a named flag for {}",
                        field.effective_name(),
                        value.shape().type_identifier,
                        command.name
                    );
                }
                _ => {
                    let flags = candidates
                        .iter()
                        .map(|(flag, _)| format!("--{flag}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    bail!(
                        "splat field {:?} ({}) is ambiguous for {}: {flags}",
                        field.effective_name(),
                        value.shape().type_identifier,
                        command.name
                    );
                }
            };
            ensure!(
                used.insert(flag),
                "several splat fields match --{flag} for {}",
                command.name,
            );
            let argument = Self::scalar(value, target).wrap_err_with(|| {
                format!(
                    "binding splat field {:?} to --{flag}",
                    field.effective_name()
                )
            })?;
            // An argument value stays in the same token even when it contains spaces,
            // starts with a dash, or resembles another shell operator.
            tokens.push(format!("--{flag}={argument}"));
        }
        Ok(tokens)
    }

    fn parameter_type(mut shape: &'static Shape) -> &'static Shape {
        loop {
            shape = match shape.def {
                Def::Option(option) => option.t(),
                Def::Pointer(pointer) if pointer.vtable.borrow_fn.is_some() => {
                    let Some(pointee) = pointer.pointee() else {
                        return shape;
                    };
                    pointee
                }
                _ => return shape,
            };
        }
    }

    fn present<'a>(mut value: Peek<'a, 'static>) -> Option<Peek<'a, 'static>> {
        loop {
            if let Ok(option) = value.into_option() {
                value = option.value()?;
            } else if let Ok(pointer) = value.into_pointer() {
                value = pointer.borrow_inner()?;
            } else {
                return Some(value);
            }
        }
    }

    fn is_compatible(source: &'static Shape, target: &'static Shape) -> bool {
        source.is_shape(target)
            || target.is_type::<CloudTerrastodonAccountArgument>()
                && (source.is_type::<CloudTerrastodonAccountId>()
                    || source.is_type::<CloudTerrastodonAccountAlias>())
            || target.is_type::<AzureTenantArgument<'static>>()
                && (source.is_type::<AzureTenantId>() || source.is_type::<AzureTenantAlias>())
            || target.is_type::<AuthSource>() && source.is_type::<AzureBearerAuthSource>()
    }

    fn scalar(value: Peek<'_, 'static>, target: &'static Shape) -> Result<String> {
        if target.is_type::<CloudTerrastodonAccountArgument>() {
            if let Ok(id) = value.get::<CloudTerrastodonAccountId>() {
                return Ok(CloudTerrastodonAccountArgument::Id(*id).to_string());
            }
            if let Ok(alias) = value.get::<CloudTerrastodonAccountAlias>() {
                return Ok(CloudTerrastodonAccountArgument::Alias(alias.clone()).to_string());
            }
        }
        if target.is_type::<AzureTenantArgument<'static>>() {
            if let Ok(id) = value.get::<AzureTenantId>() {
                return Ok(AzureTenantArgument::from(id).to_string());
            }
            if let Ok(alias) = value.get::<AzureTenantAlias>() {
                return Ok(AzureTenantArgument::from(alias).to_string());
            }
        }
        if target.is_type::<AuthSource>()
            && let Ok(source) = value.get::<AzureBearerAuthSource>()
        {
            return Ok(AuthSource::from(*source).to_string());
        }
        let scalar: Value = facet_json::from_str(&facet_json::peek_to_string(value)?)?;
        ShellRowValueExpression::scalar_argument(&scalar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facet::Facet;

    #[test]
    fn splats_authentication_fields_by_type_instead_of_name() -> Result<()> {
        #[derive(Facet)]
        struct ReorderedAccount {
            directory: AzureTenantId,
            mechanism: AzureBearerAuthSource,
            profile: CloudTerrastodonAccountId,
        }

        let account = ReorderedAccount {
            directory: "10000000-0000-4000-8000-000000000001".parse()?,
            profile: "20000000-0000-4000-8000-000000000002".parse()?,
            mechanism: AzureBearerAuthSource::AzureCli,
        };
        let flags = ShellSplat::bind(
            Peek::new(&account),
            AgentShellCommand::resolve("az ad group owner list")?,
        )?;
        assert_eq!(
            flags,
            [
                format!("--tenant={}", account.directory),
                "--auth-source=azure-cli".to_owned(),
                format!("--account={}", account.profile),
            ],
        );
        Ok(())
    }

    #[test]
    fn ambiguous_types_do_not_guess_from_the_source_field_name() -> Result<()> {
        #[derive(Facet)]
        struct Options {
            report: bool,
        }

        let error = ShellSplat::bind(
            Peek::new(&Options { report: true }),
            AgentShellCommand::resolve("az ad user lookup-address")?,
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("ambiguous")
                && error.contains("--report")
                && error.contains("--no-cache"),
            "{error}"
        );
        Ok(())
    }
}
