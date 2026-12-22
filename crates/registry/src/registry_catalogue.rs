use crate::AGENT_COMMAND_REGISTRATIONS;
use crate::CONTRACT_REGISTRATION_POINTS;
use crate::RegisteredOperation;
use crate::RegisteredShape;
use crate::RegistryFunctionEntry;
use crate::RegistryOperationEntry;
use crate::RegistryTypeContract;
use crate::RegistryTypeDefinition;
use crate::RegistryTypeEntry;
use crate::RegistryTypeKind;
use crate::RegistryTypeMember;
use crate::RegistryTypeReference;
use crate::known_function_descriptors;
use crate::known_things;
use eyre::Result;
use eyre::WrapErr;
use eyre::eyre;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Immutable, identity-based index of linked metadata. Building it only reads
/// Facet schemas and declared contracts. It never constructs an example value
/// or dispatches a command. All windows in this process share the same index.
pub struct RegistryCatalogue {
    pub types: Vec<RegistryTypeEntry>,
    pub things: Vec<RegistryTypeEntry>,
    pub operations: Vec<RegistryOperationEntry>,
    pub functions: Vec<RegistryFunctionEntry>,
    // Positions belong to this catalogue's type list and must stay in sync.
    positions: HashMap<RegisteredShape, usize>,
    references: HashMap<RegisteredShape, Vec<RegistryTypeReference>>,
}

impl RegistryCatalogue {
    pub fn linked() -> Result<&'static Self> {
        static CATALOGUE: OnceLock<RegistryCatalogue> = OnceLock::new();
        if let Some(catalogue) = CATALOGUE.get() {
            return Ok(catalogue);
        }
        let catalogue = Self::build()?;
        Ok(CATALOGUE.get_or_init(|| catalogue))
    }

    fn build() -> Result<Self> {
        let registrations = known_things()
            .into_iter()
            .map(|thing| {
                (
                    RegisteredShape::from_shape(thing.shape),
                    thing.registration_site,
                )
            })
            .collect::<HashMap<_, _>>();
        let mut references = HashMap::<RegisteredShape, Vec<RegistryTypeReference>>::new();
        let mut types = Vec::new();
        for &shape in RegisteredShape::linked() {
            let ty = shape.shape();
            for member in RegistryTypeMember::of(ty) {
                if let Some(declared) = member.declared_type {
                    references
                        .entry(declared)
                        .or_default()
                        .push(RegistryTypeReference::new(shape, member.name.clone()));
                    // A field of Option<Vec<T>> also belongs in "Used by" on T.
                    if let Some(payload) = member.definition
                        && payload != declared
                    {
                        references
                            .entry(payload)
                            .or_default()
                            .push(RegistryTypeReference::new(shape, member.name));
                    }
                }
            }
            types.push(RegistryTypeEntry {
                shape,
                name: ty.type_name().to_string(),
                qualified_name: shape.qualified_name(),
                kind: RegistryTypeKind::of(ty),
                module: ty.module_path.map(str::to_owned),
                registration: registrations.get(&shape).map(ToString::to_string),
                references: 0,
                description: ty
                    .doc
                    .iter()
                    .find(|line| !line.trim().is_empty())
                    .map(|line| line.trim().to_owned())
                    .unwrap_or_default(),
            });
        }

        let mut operations = Vec::new();
        for &(thing, operation) in RegisteredOperation::catalogue()? {
            let action_space = operation.action_space()?;
            let request = RegisteredShape::from_shape(thing.shape);
            let output = RegisteredShape::from_shape(operation.output_shape());
            let effects = operation
                .possible_effects()
                .wrap_err_with(|| format!("Reading declared effects for {request}"))?;
            for subspace in &action_space.subspaces {
                for child in &subspace.possible_children {
                    references
                        .entry(RegisteredShape::from_shape(child.operation_shape))
                        .or_default()
                        .push(RegistryTypeReference::new(
                            request,
                            format!("Child operation of {}", subspace.name),
                        ));
                }
            }
            operations.push(RegistryOperationEntry {
                name: thing.shape.type_name().to_string(),
                request,
                output: Some(output),
                output_name: Some(output.shape().type_name().to_string()),
                module: thing.shape.module_path.map(str::to_owned),
                effects,
                subspaces: action_space
                    .subspaces
                    .iter()
                    .map(|entry| entry.name.to_string())
                    .collect(),
                registration: Some(thing.registration_site.to_string()),
                shell_command: false,
                description: thing
                    .shape
                    .doc
                    .first()
                    .map(|line| line.trim().to_owned())
                    .unwrap_or_default(),
            });
        }
        for command in AGENT_COMMAND_REGISTRATIONS.iter() {
            let request = RegisteredShape::from_shape(command.shape);
            operations.push(RegistryOperationEntry {
                request,
                name: command.shape.type_name().to_string(),
                output: command.output_shape.map(RegisteredShape::from_shape),
                output_name: command.output_shape.map(|ty| ty.type_name().to_string()),
                module: command.shape.module_path.map(str::to_owned),
                effects: command.effects().collect(),
                subspaces: Vec::new(),
                registration: registrations.get(&request).map(ToString::to_string),
                shell_command: true,
                description: command
                    .shape
                    .doc
                    .first()
                    .map(|line| line.trim().to_owned())
                    .unwrap_or_default(),
            });
        }
        operations.sort_by(|a, b| {
            (&a.name, &a.module, a.shell_command).cmp(&(&b.name, &b.module, b.shell_command))
        });
        for operation in &operations {
            if let Some(output) = operation.output {
                let role = if operation.shell_command {
                    "Shell result"
                } else {
                    "Operation result"
                };
                references
                    .entry(output)
                    .or_default()
                    .push(RegistryTypeReference::new(operation.request, role.into()));
            }
        }

        let mut functions = known_function_descriptors()
            .map(RegistryFunctionEntry::from)
            .collect::<Vec<_>>();
        functions.sort_by(|a, b| {
            (
                &a.label,
                &a.input,
                &a.output,
                &a.registration_file,
                a.registration_line,
            )
                .cmp(&(
                    &b.label,
                    &b.input,
                    &b.output,
                    &b.registration_file,
                    b.registration_line,
                ))
        });
        for function in &functions {
            references
                .entry(function.input_type)
                .or_default()
                .push(RegistryTypeReference::new(
                    function.output_type,
                    format!("{} · input → output", function.label),
                ));
            references
                .entry(function.output_type)
                .or_default()
                .push(RegistryTypeReference::new(
                    function.input_type,
                    format!("{} · output ← input", function.label),
                ));
        }
        for entries in references.values_mut() {
            entries.sort_by(|a, b| {
                (&a.name, &a.usage, &a.module).cmp(&(&b.name, &b.usage, &b.module))
            });
            entries.dedup_by(|a, b| a.owner == b.owner && a.usage == b.usage);
        }
        types.sort_by(|a, b| (&a.name, &a.qualified_name).cmp(&(&b.name, &b.qualified_name)));
        let mut positions = HashMap::with_capacity(types.len());
        let mut things = Vec::with_capacity(registrations.len());
        for (index, entry) in types.iter_mut().enumerate() {
            entry.references = references.get(&entry.shape).map_or(0, Vec::len);
            positions.insert(entry.shape, index);
            if entry.registration.is_some() {
                things.push(entry.clone());
            }
        }
        Ok(Self {
            types,
            things,
            operations,
            functions,
            positions,
            references,
        })
    }

    pub fn definition(&self, shape: RegisteredShape) -> Result<RegistryTypeDefinition> {
        let index = self
            .positions
            .get(&shape)
            .ok_or_else(|| eyre!("Type {shape} is not linked"))?;
        let mut contracts = CONTRACT_REGISTRATION_POINTS
            .iter()
            .filter(|contract| contract.subject().is_shape(shape.shape()))
            .map(RegistryTypeContract::from)
            .chain(
                self.functions
                    .iter()
                    .filter_map(|function| RegistryTypeContract::for_function(shape, function)),
            )
            .collect::<Vec<_>>();
        contracts.sort_by(|a, b| {
            (&a.name, &a.function, &a.registration).cmp(&(&b.name, &b.function, &b.registration))
        });
        Ok(RegistryTypeDefinition {
            entry: self.types[*index].clone(),
            documentation: shape
                .shape()
                .doc
                .iter()
                .map(|line| line.trim())
                .collect::<Vec<_>>()
                .join("\n"),
            operations: self
                .operations
                .iter()
                .filter(|operation| operation.request == shape)
                .cloned()
                .collect(),
            members: RegistryTypeMember::of(shape.shape()),
            functions: self
                .functions
                .iter()
                .filter(|function| function.input_type == shape)
                .cloned()
                .collect(),
            contracts,
            references: self.references.get(&shape).cloned().unwrap_or_default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facet::Facet;

    #[derive(Facet)]
    #[repr(u8)]
    #[allow(
        dead_code,
        reason = "The registry reads the schema without constructing the enum"
    )]
    enum State {
        #[facet(rename = "ready")]
        Ready,
        Waiting(u64),
    }

    #[derive(Facet)]
    struct Owner {
        state: Option<Vec<State>>,
    }
    crate::register_thing!(Owner);

    #[test]
    fn definitions_follow_wrapped_members_and_index_exact_reverse_uses() -> Result<()> {
        let catalogue = RegistryCatalogue::linked()?;
        let owner = RegisteredShape::from_shape(Owner::SHAPE);
        let definition = catalogue.definition(owner)?;
        let field = &definition.members[0];
        let payload = field.definition.unwrap();
        assert_eq!(payload.shape(), State::SHAPE);
        assert_eq!(
            field.declared_type.unwrap().shape(),
            <Option<Vec<State>>>::SHAPE
        );
        let target = catalogue.definition(payload)?;
        assert!(
            target
                .members
                .iter()
                .any(|v| v.name == "Ready" && v.wire_name.as_deref() == Some("ready"))
        );
        assert!(
            target
                .members
                .iter()
                .any(|v| v.name == "Waiting.0" && v.definition.unwrap().shape() == u64::SHAPE)
        );
        assert!(
            target
                .references
                .iter()
                .any(|r| r.owner == owner && r.usage == "state")
        );
        assert!(catalogue.things.iter().any(|row| row.shape == owner));
        assert!(!catalogue.things.iter().any(|row| row.shape == payload));
        Ok(())
    }
}
