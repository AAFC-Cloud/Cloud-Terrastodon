use crate::CliCommand;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_registry::AGENT_COMMAND_REGISTRATIONS;
use cloud_terrastodon_registry::AgentCommandEffects;
use cloud_terrastodon_registry::AgentCommandRegistration;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::RegisteredOperation;
use cloud_terrastodon_registry::Thing;
use cloud_terrastodon_registry::registered_contracts;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use facet::StructKind;
use facet_reflect::HasFields;
use facet_reflect::Peek;
use figue::ConfigValue;
use figue::ConfigValueDeserializeError;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Bind a leaf selected by Figue to its shared CLI implementation.
pub struct RegisteredCliLeaf {
    pub shape: &'static Shape,
    agent_review: Option<AgentCommandRegistration>,
    pipeline_text_flag: Option<&'static str>,
    borrow: for<'mem> fn(Peek<'mem, 'static>) -> Result<&'mem dyn CliCommand>,
    decode: fn(&ConfigValue) -> Result<Box<dyn CliCommand>, ConfigValueDeserializeError>,
}

impl RegisteredCliLeaf {
    #[doc(hidden)]
    pub const fn for_operation<T>(effects: fn() -> &'static [Effect]) -> Self
    where
        T: Operation<Error = eyre::Report> + Facet<'static> + Clone + Send + Sync + 'static,
        T::Output: Facet<'static> + Send + Sync + 'static,
    {
        Self::of::<T>().with_agent_review(AgentCommandRegistration {
            shape: T::SHAPE,
            output_shape: Some(T::Output::SHAPE),
            streams_rows: T::STREAMS_ROWS,
            page_eligible: T::PAGE_ELIGIBLE,
            effects: AgentCommandEffects::Invocation(effects),
            read_only_usage: None,
        })
    }

    pub const fn of<T: CliCommand + Facet<'static> + 'static>() -> Self {
        Self {
            shape: T::SHAPE,
            agent_review: None,
            pipeline_text_flag: None,
            borrow: |value| Ok(value.get::<T>()?),
            decode: |value| {
                Ok(Box::new(figue::from_config_value::<T>(value)?) as Box<dyn CliCommand>)
            },
        }
    }

    /// Opt this leaf into agent command review.
    pub const fn with_agent_review(mut self, review: AgentCommandRegistration) -> Self {
        self.agent_review = Some(review);
        self
    }

    /// Declare the named flag (without leading `--`) whose absence causes this
    /// leaf to require pipeline `String` input even when other arguments are bound dynamically.
    pub const fn with_pipeline_text_flag(mut self, flag: &'static str) -> Self {
        self.pipeline_text_flag = Some(flag);
        self
    }

    /// Named flag whose absence requires pipeline `String` input, when declared.
    pub const fn pipeline_text_flag(&self) -> Option<&'static str> {
        self.pipeline_text_flag
    }

    fn contracts() -> Result<&'static HashMap<&'static Shape, &'static Self>> {
        fn operation_leaf(
            entry: Result<(&'static Thing, &'static RegisteredOperation)>,
        ) -> Option<Result<(&'static Thing, &'static RegisteredCliLeaf)>> {
            match entry {
                Ok((thing, operation)) => operation.adapter().map(|leaf| Ok((thing, leaf))),
                Err(error) => Some(Err(error)),
            }
        }

        static CONTRACTS: LazyLock<Result<HashMap<&Shape, &RegisteredCliLeaf>>> =
            LazyLock::new(|| {
                let mut contracts = HashMap::new();
                let operations =
                    registered_contracts::<RegisteredOperation>().filter_map(operation_leaf);
                for entry in registered_contracts::<RegisteredCliLeaf>().chain(operations) {
                    let (thing, leaf) = entry?;
                    ensure!(
                        thing.shape.is_shape(leaf.shape),
                        "CLI leaf binds the wrong arguments for {thing}"
                    );
                    if let Some(review) = &leaf.agent_review {
                        ensure!(
                            thing.shape.is_shape(review.shape),
                            "CLI leaf agent review binds the wrong arguments for {thing}"
                        );
                    }
                    ensure!(
                        !AGENT_COMMAND_REGISTRATIONS
                            .iter()
                            .any(|review| thing.shape.is_shape(review.shape)),
                        "CLI leaf contract for {thing} conflicts with a separate agent registration"
                    );
                    ensure!(
                        contracts.insert(thing.shape, leaf).is_none(),
                        "multiple CLI leaf contracts for {thing}"
                    );
                }
                Ok(contracts)
            });
        CONTRACTS.as_ref().map_err(|error| eyre!("{error:#}"))
    }

    pub fn for_shape(shape: &'static Shape) -> Result<Option<&'static Self>> {
        Ok(Self::contracts()?.get(shape).copied())
    }

    /// Resolve explicit review metadata for shared leaves and native shell commands.
    pub fn agent_review_for_shape(
        shape: &'static Shape,
    ) -> Result<Option<&'static AgentCommandRegistration>> {
        if let Some(leaf) = Self::for_shape(shape)? {
            return Ok(leaf.agent_review.as_ref());
        }
        Ok(AgentCommandRegistration::for_shape(shape))
    }

    pub(crate) fn agent_review_output_shapes() -> Vec<&'static Shape> {
        let Ok(contracts) = Self::contracts() else {
            return Vec::new();
        };
        contracts
            .values()
            .filter_map(|leaf| leaf.agent_review.as_ref()?.output_shape)
            .collect()
    }

    /// Find the argument struct payload of the selected Figue command.
    pub fn selected_value<'mem>(
        mut value: Peek<'mem, 'static>,
    ) -> Result<Option<Peek<'mem, 'static>>> {
        while let Some(mut command) = Self::subcommand_field(value) {
            if let Ok(option) = command.into_option() {
                let Some(selected) = option.value() else {
                    break;
                };
                command = selected;
            }
            let command = command.into_enum()?;
            let variant = command.active_variant()?;
            if variant.data.kind != StructKind::TupleStruct || variant.data.fields.len() != 1 {
                return Ok(None);
            }
            let Some(payload) = command
                .field(0)?
                .filter(|payload| payload.into_struct().is_ok())
            else {
                return Ok(None);
            };
            value = payload;
        }
        Ok(Some(value))
    }

    pub fn is_subcommand_field(field: &facet::Field) -> bool {
        field.has_attr(Some("args"), "subcommand")
            || field
                .attributes
                .iter()
                .any(|attr| matches!(attr.get_as::<figue::Attr>(), Some(figue::Attr::Subcommand)))
    }

    fn subcommand_field<'mem>(value: Peek<'mem, 'static>) -> Option<Peek<'mem, 'static>> {
        value
            .into_struct()
            .ok()?
            .fields()
            .find_map(|(field, child)| {
                if Self::is_subcommand_field(&field) {
                    Some(child)
                } else if field.is_flattened() {
                    Self::subcommand_field(child)
                } else {
                    None
                }
            })
    }

    /// Borrow the selected leaf from its parsed arguments.
    pub fn borrow_selected<'mem>(
        value: Peek<'mem, 'static>,
    ) -> Result<Option<&'mem dyn CliCommand>> {
        Self::for_shape(value.shape())?
            .map(|leaf| (leaf.borrow)(value))
            .transpose()
    }

    /// Decode the arguments of a selected Figue variant into an owned leaf.
    pub fn decode_selected(
        &self,
        root: &ConfigValue,
        selected: &ConfigValue,
    ) -> Result<Option<Box<dyn CliCommand>>, ConfigValueDeserializeError> {
        let (ConfigValue::Object(root), ConfigValue::Enum(selected)) = (root, selected) else {
            return Ok(None);
        };
        let mut payload = root.clone();
        payload.value = selected.value.fields.clone();
        payload.span = selected.span;
        payload.provenance = selected.provenance.clone();
        (self.decode)(&ConfigValue::Object(payload)).map(Some)
    }
}

/// Register the CLI adapter for an independently registered Thing.
///
/// Supply `agent_review = { ... }` to admit the leaf for agent review.
/// Use `invocation` to derive catalogue effects from the same contract as the
/// leaf's invocation plan. Older leaves can declare `local_effects` and `requests`.
#[macro_export]
macro_rules! register_cli_leaf {
    ($args:ty, agent_review = {
        local_effects: $effects:expr,
        requests: $requests:expr,
        output_shape: $output:expr,
        read_only_usage: $usage:expr
        $(, page_eligible: $page_eligible:expr)?
        $(, pipeline_text_flag: $pipeline_text_flag:expr)? $(,)?
    } $(,)?) => {
        $crate::register_cli_leaf!(@register $args,
            $crate::__registry::AgentCommandRegistration::of::<$args>(
                $effects, $requests, $output,
            ).with_read_only_usage($usage)
            $(.with_page_eligibility($page_eligible))?
            $(, pipeline_text_flag = $pipeline_text_flag)?
        );
    };
    ($args:ty $(,)?) => {
        $crate::register_cli_leaf!(@register $args);
    };
    (@register $args:ty $(, $review:expr)? $(, pipeline_text_flag = $pipeline_text_flag:expr)?) => {
        const _: () = {
            #[$crate::__linkme::distributed_slice($crate::__registry::CONTRACT_REGISTRATION_POINTS)]
            #[linkme(crate = $crate::__linkme)]
            static CLI_LEAF: $crate::__registry::ContractRegistration =
                $crate::__registry::ContractRegistration::of::<$args, _>(
                    &$crate::RegisteredCliLeaf::of::<$args>()
                        $(.with_agent_review($review))?
                        $(.with_pipeline_text_flag($pipeline_text_flag))?,
                    $crate::__registry::RegistrationSite::new(::core::file!(), ::core::line!()),
                );
        };
    };
}
