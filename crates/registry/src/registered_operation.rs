use crate::ActionSpace;
use crate::ActionSubspaceSpec;
use crate::Effect;
use crate::FunctionKind;
use crate::KNOWN_FUNCTION_DESCRIPTORS;
use crate::SingleActionSubspace;
use crate::Thing;
use crate::TransitiveActionSubspaceSnapshot;
use crate::canonical_operation_name;
use crate::describe_shape;
use crate::registered_contracts;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Shape;
use std::any::Any;
use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

/// An operation's action space, output shape, and invocation adapter, registered
/// against its argument `Thing`.
pub struct RegisteredOperation {
    operation_shape: &'static Shape,
    output_shape: &'static Shape,
    action_space: fn() -> Result<&'static ActionSpace>,
    adapter: &'static (dyn Any + Sync),
}

impl fmt::Debug for RegisteredOperation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegisteredOperation")
            .field("operation", &describe_shape(self.operation_shape))
            .field("output", &describe_shape(self.output_shape))
            .finish_non_exhaustive()
    }
}

impl RegisteredOperation {
    pub const fn new(
        operation_shape: &'static Shape,
        output_shape: &'static Shape,
        action_space: fn() -> Result<&'static ActionSpace>,
        adapter: &'static (dyn Any + Sync),
    ) -> Self {
        Self {
            operation_shape,
            output_shape,
            action_space,
            adapter,
        }
    }

    pub const fn operation_shape(&self) -> &'static Shape {
        self.operation_shape
    }

    pub const fn output_shape(&self) -> &'static Shape {
        self.output_shape
    }

    pub fn action_space(&self) -> Result<&'static ActionSpace> {
        (self.action_space)()
    }

    pub fn adapter<T: Any + Sync>(&self) -> Option<&'static T> {
        let adapter: &'static dyn Any = self.adapter;
        adapter.downcast_ref()
    }

    /// Every explicitly registered operation contract across the linked workspace.
    pub fn catalogue() -> Result<&'static [(&'static Thing, &'static Self)]> {
        static CATALOGUE: LazyLock<Result<Vec<(&Thing, &RegisteredOperation)>>> =
            LazyLock::new(|| {
                let mut entries =
                    registered_contracts::<RegisteredOperation>().collect::<Result<Vec<_>>>()?;
                let mut seen = HashMap::new();
                for (thing, operation) in &entries {
                    ensure!(
                        thing.shape.is_shape(operation.operation_shape),
                        "registered operation binds {}, but its contract targets {thing}",
                        describe_shape(operation.operation_shape),
                    );
                    ensure!(
                        seen.insert(thing.shape, *operation).is_none(),
                        "multiple RegisteredOperation contracts for {thing}"
                    );
                }
                entries.sort_unstable_by_key(|(thing, _)| describe_shape(thing.shape));
                Ok(entries)
            });
        CATALOGUE.as_deref().map_err(|error| eyre!("{error:#}"))
    }

    fn by_shape() -> Result<&'static HashMap<&'static Shape, &'static Self>> {
        static BY_SHAPE: LazyLock<Result<HashMap<&Shape, &RegisteredOperation>>> =
            LazyLock::new(|| {
                let mut map = HashMap::new();
                for (thing, operation) in RegisteredOperation::catalogue()? {
                    map.insert(thing.shape, *operation);
                }
                Ok(map)
            });
        BY_SHAPE.as_ref().map_err(|error| eyre!("{error:#}"))
    }

    fn legacy_action_spaces() -> Result<&'static HashMap<&'static Shape, ActionSpace>> {
        static LEGACY: LazyLock<Result<HashMap<&Shape, ActionSpace>>> = LazyLock::new(|| {
            let registered = RegisteredOperation::by_shape()?;
            let mut legacy = HashMap::new();
            for descriptor in KNOWN_FUNCTION_DESCRIPTORS {
                if descriptor.kind != FunctionKind::AsyncInvoke {
                    continue;
                }
                if registered.contains_key(&descriptor.input_shape)
                    || legacy.contains_key(&descriptor.input_shape)
                {
                    continue;
                }
                let effects = descriptor.effects();
                let space = ActionSpace::build::<SingleActionSubspace>(
                    descriptor.input_shape,
                    |_| ActionSubspaceSpec::leaf(effects),
                )?;
                legacy.insert(descriptor.input_shape, space);
            }
            Ok(legacy)
        });
        LEGACY.as_ref().map_err(|error| eyre!("{error:#}"))
    }

    /// Resolve a synthetic leaf snapshot for a legacy `register_executable_request!`
    /// operation by its canonical or `std::any::type_name` operation identifier.
    pub fn legacy_snapshot_for_name(name: &str) -> Option<TransitiveActionSubspaceSnapshot> {
        static BY_NAME: LazyLock<HashMap<String, TransitiveActionSubspaceSnapshot>> =
            LazyLock::new(|| {
                let mut map = HashMap::new();
                for descriptor in KNOWN_FUNCTION_DESCRIPTORS {
                    if descriptor.kind != FunctionKind::AsyncInvoke {
                        continue;
                    }
                    let operation = canonical_operation_name(descriptor.input_shape);
                    map.entry(operation.clone()).or_insert_with(|| {
                        TransitiveActionSubspaceSnapshot {
                            operation,
                            subspace: "default".to_owned(),
                            direct_effects: descriptor.effects().to_vec(),
                            children: Vec::new(),
                        }
                    });
                }
                map
            });
        BY_NAME.get(name).cloned()
    }

    /// Look up the explicitly registered operation contract for a Facet shape.
    pub fn for_shape(shape: &'static Shape) -> Result<Option<&'static Self>> {
        Ok(Self::by_shape()?.get(shape).copied())
    }

    /// Resolve the `ActionSpace` for a registered `Operation` or a legacy
    /// `register_executable_request!` leaf so mixed graphs expand seamlessly.
    pub fn action_space_for_shape(shape: &'static Shape) -> Result<&'static ActionSpace> {
        if let Some(operation) = Self::for_shape(shape)? {
            return operation.action_space();
        }
        if let Some(space) = Self::legacy_action_spaces()?.get(shape) {
            return Ok(space);
        }
        Err(eyre!(
            "operation {} has no RegisteredOperation or legacy executable request registration",
            describe_shape(shape)
        ))
    }

    /// Expand one subspace of this operation into a transitive snapshot tree.
    pub fn expand_snapshot(&self, subspace_index: usize) -> Result<TransitiveActionSubspaceSnapshot> {
        self.action_space()?
            .expand_snapshot(subspace_index, &Self::action_space_for_shape)
    }

    /// Expand one subspace of the given registered operation shape.
    pub fn expand_snapshot_for_shape(
        shape: &'static Shape,
        subspace_index: usize,
    ) -> Result<TransitiveActionSubspaceSnapshot> {
        Self::action_space_for_shape(shape)?
            .expand_snapshot(subspace_index, &Self::action_space_for_shape)
    }

    /// Collect every distinct effect reachable across all subspaces of this operation.
    pub fn possible_effects(&self) -> Result<Vec<Effect>> {
        self.action_space()?
            .possible_effects(&Self::action_space_for_shape)
    }

    /// True when at least one subspace of this operation is transitively read-only.
    pub fn has_read_only_subspace(&self) -> Result<bool> {
        self.action_space()?
            .has_read_only_subspace(&Self::action_space_for_shape)
    }

    /// Collect non-empty Facet doc comments from read-only subspaces of this operation.
    pub fn read_only_subspace_docs(&self) -> Result<Vec<&'static str>> {
        let mut docs = Vec::new();
        for entry in self
            .action_space()?
            .read_only_subspaces(&Self::action_space_for_shape)?
        {
            for line in entry.doc {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    docs.push(trimmed);
                }
            }
        }
        Ok(docs)
    }
}

/// Register an operation for an independently registered argument `Thing`.
///
/// - `cli { ask_by_default: ... }` attaches a `RegisteredCliLeaf` adapter and
///   derives effects and read-only subspace metadata directly from the
///   operation's `ActionSubspace` enum.
/// - The default form exposes a typed SDK `Operation` to runtime discovery and
///   invocation.
#[macro_export]
macro_rules! register_operation {
    ($args:ty, cli { ask_by_default: $ask:expr $(,)? } $(,)?) => {
        const _: () = {
            fn action_space() -> ::eyre::Result<&'static $crate::ActionSpace> {
                static SPACE: ::std::sync::LazyLock<::eyre::Result<$crate::ActionSpace>> =
                    ::std::sync::LazyLock::new(|| {
                        $crate::ActionSpace::build::<
                            <$args as ::cloud_terrastodon_execution::Operation>::Subspace,
                        >(
                            <$args as ::facet::Facet<'static>>::SHAPE,
                            <$args as ::cloud_terrastodon_execution::Operation>::subspace_spec,
                        )
                    });
                SPACE
                    .as_ref()
                    .map_err(|error| ::eyre::eyre!("{error:#}"))
            }

            fn possible_effects() -> &'static [$crate::Effect] {
                static EFFECTS: ::std::sync::LazyLock<Vec<$crate::Effect>> =
                    ::std::sync::LazyLock::new(|| {
                        let shape = <$args as ::facet::Facet<'static>>::SHAPE;
                        match action_space().and_then(|space| {
                            space.possible_effects(
                                &$crate::RegisteredOperation::action_space_for_shape,
                            )
                        }) {
                            Ok(effects) => effects,
                            Err(error) => panic!(
                                "invalid ActionSpace for CLI operation {}: {error:#}",
                                $crate::describe_shape(shape),
                            ),
                        }
                    });
                EFFECTS.as_slice()
            }

            static ADAPTER: ::cloud_terrastodon_app::RegisteredCliLeaf =
                ::cloud_terrastodon_app::RegisteredCliLeaf::for_operation::<$args>(
                    possible_effects,
                    $ask,
                );

            $crate::register_operation!(
                @contract
                $args,
                <<$args as ::cloud_terrastodon_execution::Operation>::Output as ::facet::Facet<'static>>::SHAPE,
                action_space,
                &ADAPTER
            );
        };
    };
    ($request:ty $(,)?) => {
        const _: () = {
            fn action_space() -> ::eyre::Result<&'static $crate::ActionSpace> {
                static SPACE: ::std::sync::LazyLock<::eyre::Result<$crate::ActionSpace>> =
                    ::std::sync::LazyLock::new(|| {
                        $crate::ActionSpace::build::<
                            <$request as ::cloud_terrastodon_execution::Operation>::Subspace,
                        >(
                            <$request as ::facet::Facet<'static>>::SHAPE,
                            <$request as ::cloud_terrastodon_execution::Operation>::subspace_spec,
                        )
                    });
                SPACE
                    .as_ref()
                    .map_err(|error| ::eyre::eyre!("{error:#}"))
            }

            fn possible_effects() -> &'static [$crate::Effect] {
                static EFFECTS: ::std::sync::LazyLock<Vec<$crate::Effect>> =
                    ::std::sync::LazyLock::new(|| {
                        let shape = <$request as ::facet::Facet<'static>>::SHAPE;
                        let effects = match action_space().and_then(|space| {
                            space.possible_effects(
                                &$crate::RegisteredOperation::action_space_for_shape,
                            )
                        }) {
                            Ok(effects) => effects,
                            Err(error) => panic!(
                                "invalid ActionSpace for SDK operation {}: {error:#}",
                                $crate::describe_shape(shape),
                            ),
                        };
                        assert!(
                            !effects.is_empty(),
                            "executable requests must declare nonempty effects"
                        );
                        effects
                    });
                EFFECTS.as_slice()
            }

            #[$crate::distributed_slice(
                ::cloud_terrastodon_registry_execution::KNOWN_RUNTIME_FUNCTIONS
            )]
            #[linkme(crate = $crate::__linkme)]
            static ADAPTER: ::cloud_terrastodon_registry_execution::RuntimeFunction =
                ::cloud_terrastodon_registry_execution::RuntimeFunction::for_operation::<$request>(
                    possible_effects,
                    $crate::RegistrationSite::new(file!(), line!()),
                );

            #[$crate::distributed_slice($crate::KNOWN_FUNCTION_DESCRIPTORS)]
            #[linkme(crate = $crate::__linkme)]
            static DESCRIPTOR: &$crate::FunctionDescriptor = ADAPTER.descriptor();

            impl $request {
                /// The linked descriptor used by runtime verification.
                pub const REGISTERED_EXECUTABLE_REQUEST:
                    ::cloud_terrastodon_registry_execution::Function =
                    ::cloud_terrastodon_registry_execution::Function::Runtime(&ADAPTER);
            }

            $crate::register_operation!(
                @contract
                $request,
                <<$request as ::cloud_terrastodon_execution::Operation>::Output as ::facet::Facet<'static>>::SHAPE,
                action_space,
                &ADAPTER
            );
        };
    };
    (@contract $arguments:ty, $output_shape:expr, $action_space:expr, $adapter:expr) => {
        #[$crate::distributed_slice($crate::CONTRACT_REGISTRATION_POINTS)]
        #[linkme(crate = $crate::__linkme)]
        static OPERATION: $crate::ContractRegistration =
            $crate::ContractRegistration::of::<$arguments, _>(
                &$crate::RegisteredOperation::new(
                    <$arguments as ::facet::Facet<'static>>::SHAPE,
                    $output_shape,
                    $action_space,
                    $adapter,
                ),
                $crate::RegistrationSite::new(file!(), line!()),
            );
    };
}
