use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_registry::RegisteredShape;
use cloud_terrastodon_registry::RegistryCatalogue;
use eyre::Result;
use facet::Facet;

/// Show a type's fields, variants, functions, registered contracts and references.
/// Shared by the terminal dispatcher and the Shell registry's copyable address.
#[derive(Debug, Clone, Facet)]
pub struct RegistryTypeShowArgs {
    /// Unambiguous type name or the qualified name from registry type list.
    #[facet(figue::positional)]
    pub name: RegisteredShape,
}

impl RegistryTypeShowArgs {
    pub fn invoke(self) -> Result<CliOutput> {
        Ok(CliOutput::facet(
            RegistryCatalogue::linked()?.definition(self.name)?,
        ))
    }
}

cloud_terrastodon_registry::register_thing!(RegistryTypeShowArgs);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
    use cloud_terrastodon_auth_types::AuthSource;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
    use cloud_terrastodon_registry::RegistryTypeDefinition;

    #[test]
    fn registry_browses_auth_source_and_finds_the_request_field_offline() -> Result<()> {
        let catalogue = RegistryCatalogue::linked()?;
        let auth = RegisteredShape::from_shape(AzureDevOpsAuthenticationArgs::SHAPE);
        let request = RegisteredShape::from_shape(OperationAuthorizationDecisionRequest::SHAPE);
        assert!(
            catalogue
                .definition(request)?
                .members
                .iter()
                .any(|field| field.name == "origin")
        );
        let member = catalogue
            .definition(auth)?
            .members
            .into_iter()
            .find(|f| f.name == "auth_source")
            .unwrap();
        let name = member.definition.unwrap();
        assert_eq!(name.shape(), AuthSource::SHAPE);
        let output = RegistryTypeShowArgs {
            name: name.qualified_name().parse()?,
        }
        .invoke()?;
        let definition = output
            .peek_facet()
            .unwrap()
            .get::<RegistryTypeDefinition>()?;
        assert!(
            definition
                .members
                .iter()
                .any(|field| field.name == "PersonalAccessToken")
        );
        assert!(
            definition
                .references
                .iter()
                .any(|r| r.owner == auth && r.usage == "auth_source")
        );
        let mut unresolved = Vec::new();
        for entry in &catalogue.types {
            if entry.qualified_name.parse::<RegisteredShape>().ok() != Some(entry.shape) {
                unresolved.push(entry.qualified_name.clone());
            }
        }
        assert!(
            unresolved.is_empty(),
            "{} unresolved links, examples {:?}",
            unresolved.len(),
            &unresolved[..unresolved.len().min(32)]
        );
        Ok(())
    }
}
