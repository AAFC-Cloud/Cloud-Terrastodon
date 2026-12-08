use crate::AgentShellCommand;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellVariables;
use crate::shell_row_value_expression::ShellRowValueExpression;
use crate::shell_scalar_list::shell_list_values;
use crate::shell_scalar_list::shell_scalar_list;
use crate::shell_set_difference::ShellSetDifference;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_reflect::Peek;
use facet_value::Value;
use std::collections::HashSet;
use teamy_cancellation::CancellationScope;

/// Compare two collections by scalar values or a field shared by their rows.
#[derive(Facet)]
pub struct SetDiffCommand {
    /// Variable containing the expected values.
    #[facet(figue::named)]
    pub against: String,

    /// Field or dotted field path on both sides. Keep the original unmatched rows.
    #[facet(figue::named)]
    pub key: Option<String>,
}

impl SetDiffCommand {
    fn validate(&self) -> Result<()> {
        ensure!(
            !self.against.is_empty(),
            "set-diff requires an expected variable"
        );
        ensure!(
            self.key
                .as_deref()
                .is_none_or(|path| path.split('.').all(|part| !part.is_empty())),
            "set-diff requires a key field name between dots"
        );
        Ok(())
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        self.validate()?;
        let command = AgentShellCommand::for_args(self)?;
        let mut invocation = format!("{} --against {:?}", command.name, self.against);
        if let Some(key) = &self.key {
            invocation.push_str(&format!(" --key {key:?}"));
        }
        Ok((command, invocation, false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        variables: Option<&ShellVariables>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        self.validate()?;
        let Some(input) = input else {
            bail!("set-diff requires actual values from a previous command");
        };
        let expected = variables
            .and_then(|variables| variables.get(&self.against))
            .and_then(CliOutput::peek_facet_rows)
            .ok_or_else(|| eyre!("expected set variable {:?} is unavailable", self.against))?;
        let expected = self
            .rows_with_keys(expected, scope)
            .wrap_err_with(|| format!("reading expected values from {:?}", self.against))?;
        input.project_facet_rows(|actual| {
            let actual = self
                .rows_with_keys(actual, scope)
                .wrap_err("reading actual values")?;
            Ok(ShellSetDifference {
                missing: Self::difference(&expected, &actual, scope)?,
                unexpected: Self::difference(&actual, &expected, scope)?,
            })
        })
    }

    fn rows_with_keys(
        &self,
        value: Peek<'_, 'static>,
        scope: &CancellationScope,
    ) -> Result<Vec<(Value, Value)>> {
        let Some(path) = self.key.as_deref() else {
            return Ok(shell_scalar_list(value, scope)?
                .into_iter()
                .map(|value| (value.clone(), value))
                .collect());
        };
        shell_list_values(value, scope)?
            .into_iter()
            .enumerate()
            .map(|(index, row)| {
                scope.bail_if_cancelled()?;
                let key =
                    ShellRowValueExpression::lookup(&row, path.split('.')).wrap_err_with(|| {
                        format!("reading set-diff key {path:?} on row {}", index + 1)
                    })?;
                ensure!(
                    !key.is_null() && key.as_object().is_none() && key.as_array().is_none(),
                    "set-diff key {path:?} on row {} must be a non-null scalar",
                    index + 1,
                );
                Ok((key.clone(), row))
            })
            .collect()
    }

    fn difference(
        first: &[(Value, Value)],
        second: &[(Value, Value)],
        scope: &CancellationScope,
    ) -> Result<Vec<Value>> {
        let mut seen = HashSet::with_capacity(second.len());
        for (key, _) in second {
            scope.bail_if_cancelled()?;
            seen.insert(key);
        }
        let mut difference = Vec::new();
        for (key, value) in first {
            scope.bail_if_cancelled()?;
            if seen.insert(key) {
                difference.push(value.clone());
            }
        }
        Ok(difference)
    }
}

cloud_terrastodon_registry::register_thing!(SetDiffCommand);
cloud_terrastodon_registry::register_agent_command!(
    SetDiffCommand,
    ask_by_default: false,
    effects = [Read],
);
crate::register_shell_command_context!(
    SetDiffCommand,
    ShellCommandContextRequirement::new::<SetDiffCommand>()
        .with_required_contexts(&[ShellContextKind::ShellWorkspace]),
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field_command::FieldCommand;
    use crate::lines_command::LinesCommand;
    use crate::select_command::SelectCommand;
    use crate::where_variant_command::WhereVariantCommand;
    use cloud_terrastodon_azure::ArbitraryJson;
    use cloud_terrastodon_azure::EntraDirectoryObject;
    use cloud_terrastodon_azure::EntraDirectoryObjectGroup;
    use cloud_terrastodon_azure::EntraDirectoryObjectUser;
    use facet_value::peek_to_value;
    use std::collections::BTreeMap;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn compares_records_by_key_and_preserves_the_first_unmatched_row() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let shared_id = "11111111-1111-4111-8111-111111111111";
            let missing_id = "22222222-2222-4222-8222-222222222222";
            let unexpected_id = "33333333-3333-4333-8333-333333333333";
            let user = |id: &str, name: &str| {
                eyre::Ok(Arc::new(EntraDirectoryObjectUser {
                    id: id.parse()?,
                    display_name: Some(name.to_owned()),
                    mail: None,
                    user_principal_name: None,
                }))
            };
            let mut variables = ShellVariables::default();
            let against = variables.store(CliOutput::facet(vec![
                user(shared_id, "Expected display name")?,
                user(missing_id, "First missing record")?,
                user(missing_id, "Duplicate missing record")?,
            ]));
            let actual: Value = facet_json::from_str(&format!(
                r#"[
                    {{"id":"{shared_id}","displayName":"Actual display name"}},
                    {{"id":"{unexpected_id}","displayName":"First unexpected record"}},
                    {{"id":"{unexpected_id}","displayName":"Duplicate unexpected record"}}
                ]"#
            ))?;
            let output = SetDiffCommand {
                against,
                key: Some("id".to_owned()),
            }
            .invoke(Some(CliOutput::facet(actual)), Some(&variables), &scope)?;
            let difference = output.peek_facet().unwrap().get::<ShellSetDifference>()?;
            for (rows, expected) in [
                (&difference.missing, "First missing record"),
                (&difference.unexpected, "First unexpected record"),
            ] {
                let [row] = rows.as_slice() else {
                    panic!("expected exactly one unmatched row");
                };
                assert_eq!(
                    row.as_object().unwrap()["displayName"]
                        .as_string()
                        .unwrap()
                        .as_str(),
                    expected
                );
            }
            Ok(())
        })
    }

    #[test]
    fn rejects_invalid_record_keys_with_the_side_and_row_number() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let mut variables = ShellVariables::default();
            let against = variables.store(CliOutput::facet(facet_json::from_str::<Value>(
                r#"[{"profile":{"id":"known"}}]"#,
            )?));
            for (actual, expected_message) in [
                (
                    r#"[{"profile":{"id":"known"}},{"profile":{}}]"#,
                    "row has no field or item \"id\"",
                ),
                (
                    r#"[{"profile":{"id":"known"}},{"profile":{"id":[]}}]"#,
                    "must be a non-null scalar",
                ),
                (
                    r#"[{"profile":{"id":"known"}},{"profile":{"id":null}}]"#,
                    "must be a non-null scalar",
                ),
            ] {
                let actual: Value = facet_json::from_str(actual)?;
                let error = SetDiffCommand {
                    against: against.clone(),
                    key: Some("profile.id".to_owned()),
                }
                .invoke(Some(CliOutput::facet(actual)), Some(&variables), &scope)
                .unwrap_err();
                let message = format!("{error:#}");
                assert!(message.contains("reading actual values"), "{message}");
                assert!(message.contains("key \"profile.id\" on row 2"), "{message}");
                assert!(message.contains(expected_message), "{message}");
            }
            Ok(())
        })
    }

    #[test]
    fn compares_expected_ids_to_direct_group_users() -> Result<()> {
        #[derive(Facet)]
        struct WorkItemFields {
            #[facet(flatten)]
            custom: BTreeMap<String, ArbitraryJson>,
        }

        CancellationToken::new().with_scope(|scope| {
            let shared_id = "11111111-1111-4111-8111-111111111111";
            let missing_id = "22222222-2222-4222-8222-222222222222";
            let unexpected_id = "33333333-3333-4333-8333-333333333333";
            let key = "Custom.ExpectedIds";
            let fields = WorkItemFields {
                custom: BTreeMap::from([(
                    key.to_owned(),
                    ArbitraryJson::from_text(&format!("  {shared_id}\r\n\r\n{missing_id}\n")),
                )]),
            };
            let expected = FieldCommand {
                key: key.to_owned(),
            }
            .invoke(Some(CliOutput::facet(fields)), &scope)?;
            let expected = LinesCommand {}.invoke(Some(expected), &scope)?;

            let user = |id: &str| {
                eyre::Ok(EntraDirectoryObjectUser {
                    id: id.parse()?,
                    display_name: None,
                    mail: None,
                    user_principal_name: None,
                })
            };
            let select_id = |output| {
                SelectCommand {
                    each: None,
                    fields: vec!["id".to_owned()],
                    parallel: true,
                    throttle_limit: None,
                }
                .invoke(Some(output), &scope)
            };
            let mut expected_ids = Vec::new();
            for id in expected.peek_facet().unwrap().get::<Vec<String>>()? {
                // Use the same typed output as the exact address lookup before
                // applying the projection performed inside for-each.
                let output = select_id(CliOutput::facet(Arc::new(user(id)?)))?;
                expected_ids.push(peek_to_value(output.peek_facet().unwrap())?);
            }
            let mut variables = ShellVariables::default();
            let against = variables.store(CliOutput::facet(expected_ids));

            let unexpected = Arc::new(EntraDirectoryObject::User(user(unexpected_id)?));
            let actual = CliOutput::facet(vec![
                Arc::new(EntraDirectoryObject::User(user(shared_id)?)),
                Arc::clone(&unexpected),
                Arc::new(EntraDirectoryObject::Group(EntraDirectoryObjectGroup {
                    id: missing_id.parse()?,
                    display_name: None,
                })),
                unexpected,
            ]);
            let actual = WhereVariantCommand {
                variant: "user".to_owned(),
            }
            .invoke(Some(actual), &scope)?;
            let actual = select_id(actual)?;
            let output = SetDiffCommand { against, key: None }.invoke(
                Some(actual),
                Some(&variables),
                &scope,
            )?;
            let difference = output.peek_facet().unwrap().get::<ShellSetDifference>()?;
            assert_eq!(difference.missing, [Value::from(missing_id)]);
            assert_eq!(difference.unexpected, [Value::from(unexpected_id)]);
            Ok(())
        })
    }
}
