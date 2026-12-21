use super::RegistryTypeListArgs;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_registry::RegisteredShape;
use cloud_terrastodon_shell::RegistryTypeShowArgs;
use eyre::Result;
use facet::Facet;

/// Inspect linked Facet definitions without invoking a command.
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct RegistryTypeArgs {
    #[facet(figue::subcommand)]
    pub command: RegistryTypeCommand,
}

#[derive(Debug, Clone, Arbitrary, Facet)]
#[repr(u8)]
pub enum RegistryTypeCommand {
    /// List all reachable types, including nested fields and enum payloads.
    List(RegistryTypeListArgs),
    /// Show fields, variants and references for one type.
    Show(#[arbitrary(with = arbitrary_type)] RegistryTypeShowArgs),
}

fn arbitrary_type(input: &mut Unstructured<'_>) -> arbitrary::Result<RegistryTypeShowArgs> {
    Ok(RegistryTypeShowArgs {
        name: *input.choose(RegisteredShape::linked())?,
    })
}

impl RegistryTypeArgs {
    pub fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        match self.command {
            RegistryTypeCommand::List(args) => args.invoke(scope),
            RegistryTypeCommand::Show(args) => args.invoke(),
        }
    }
}

cloud_terrastodon_registry::register_thing!(RegistryTypeArgs);
cloud_terrastodon_registry::register_arbitrary!(RegistryTypeArgs);
cloud_terrastodon_registry::register_thing!(RegistryTypeCommand);
cloud_terrastodon_registry::register_arbitrary!(RegistryTypeCommand);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
    use cloud_terrastodon_registry::RegistryCatalogue;
    use cloud_terrastodon_registry::RegistryTypeDefinition;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn registry_addresses_round_trip_in_the_full_host() -> Result<()> {
        let catalogue = RegistryCatalogue::linked()?;
        let unresolved = catalogue
            .types
            .iter()
            .filter(|row| row.qualified_name.parse::<RegisteredShape>().ok() != Some(row.shape))
            .map(|row| row.qualified_name.as_str())
            .collect::<Vec<_>>();
        assert!(
            unresolved.is_empty(),
            "Ambiguous type addresses {unresolved:?}"
        );
        let request = RegisteredShape::from_shape(OperationAuthorizationDecisionRequest::SHAPE);
        let wrapper = catalogue
            .definition(request)?
            .members
            .into_iter()
            .find(|row| row.name == "canonical_arguments")
            .and_then(|field| field.declared_type)
            .unwrap();
        CancellationToken::new()
            .with_async_scope(async |scope| {
                for shape in [request, wrapper] {
                    let name = shape.qualified_name();
                    let args: RegistryTypeArgs = figue::from_slice(&["show", name.as_str()])
                        .into_result()?
                        .get();
                    let output = args.invoke(&scope)?;
                    let definition = output
                        .peek_facet()
                        .unwrap()
                        .get::<RegistryTypeDefinition>()?;
                    assert_eq!(definition.entry.shape, shape);
                    let restored: RegistryTypeDefinition =
                        facet_json::from_str(&facet_json::to_string(definition)?)?;
                    assert_eq!(restored.entry.shape, shape);
                    assert!(
                        restored
                            .members
                            .iter()
                            .any(|field| field.definition.is_some())
                    );
                }
                eyre::Ok(())
            })
            .await
    }
}
