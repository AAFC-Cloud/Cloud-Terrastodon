use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_registry::Thing;
use cloud_terrastodon_registry::describe_shape;
use cloud_terrastodon_registry::registered_contracts;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use std::any::Any;
use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

type PrepareHookFn = for<'a> fn(
    &'a mut (dyn Any + Send),
    &'a CloudTerrastodonExecutor,
) -> ExecutionFuture<'a, Option<ResolvedAuthenticationScope>>;

/// Orthogonal pre-approval identity-pinning hook attached to an operation `Thing`.
pub struct RegisteredCliPrepare {
    operation_shape: &'static Shape,
    prepare: PrepareHookFn,
}

impl fmt::Debug for RegisteredCliPrepare {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegisteredCliPrepare")
            .field("operation", &describe_shape(self.operation_shape))
            .finish_non_exhaustive()
    }
}

impl RegisteredCliPrepare {
    #[doc(hidden)]
    pub const fn new<Op: Facet<'static> + 'static>(prepare: PrepareHookFn) -> Self {
        Self {
            operation_shape: Op::SHAPE,
            prepare,
        }
    }

    fn contracts() -> Result<&'static HashMap<&'static Shape, &'static Self>> {
        static CONTRACTS: LazyLock<Result<HashMap<&Shape, &RegisteredCliPrepare>>> =
            LazyLock::new(|| {
                let mut map = HashMap::new();
                for entry in registered_contracts::<RegisteredCliPrepare>() {
                    let (thing, hook): (&Thing, &RegisteredCliPrepare) = entry?;
                    ensure!(
                        thing.shape.is_shape(hook.operation_shape),
                        "CLI prepare hook binds {}, but its contract targets {thing}",
                        describe_shape(hook.operation_shape),
                    );
                    ensure!(
                        map.insert(thing.shape, hook).is_none(),
                        "multiple CLI prepare hooks for {thing}"
                    );
                }
                Ok(map)
            });
        CONTRACTS.as_ref().map_err(|error| eyre!("{error:#}"))
    }

    pub fn for_shape(shape: &'static Shape) -> Result<Option<&'static Self>> {
        Ok(Self::contracts()?.get(shape).copied())
    }

    /// Run this operation's registered prepare hook, when one is attached.
    pub fn prepare<'a, Op>(
        operation: &'a mut Op,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<ResolvedAuthenticationScope>>
    where
        Op: Facet<'static> + Send + 'static,
    {
        Box::pin(async move {
            let Some(hook) = Self::for_shape(Op::SHAPE)? else {
                return Ok(None);
            };
            (hook.prepare)(operation, executor).await
        })
    }
}

/// Register an orthogonal pre-approval prepare hook for an `Operation` CLI leaf.
#[macro_export]
macro_rules! register_cli_prepare {
    ($op:ty, $prepare:path $(,)?) => {
        const _: () = {
            fn run<'a>(
                value: &'a mut (dyn ::std::any::Any + Send),
                executor: &'a ::cloud_terrastodon_execution::CloudTerrastodonExecutor,
            ) -> ::cloud_terrastodon_execution::ExecutionFuture<
                'a,
                Option<::cloud_terrastodon_execution::ResolvedAuthenticationScope>,
            > {
                Box::pin(async move {
                    let Some(args) = value.downcast_mut::<$op>() else {
                        ::eyre::bail!(
                            "CLI prepare hook for {} received an unexpected argument type",
                            ::std::any::type_name::<$op>()
                        );
                    };
                    $prepare(args, executor).await
                })
            }

            #[$crate::__linkme::distributed_slice($crate::__registry::CONTRACT_REGISTRATION_POINTS)]
            #[linkme(crate = $crate::__linkme)]
            static CLI_PREPARE: $crate::__registry::ContractRegistration =
                $crate::__registry::ContractRegistration::of::<$op, _>(
                    &$crate::RegisteredCliPrepare::new::<$op>(run),
                    $crate::__registry::RegistrationSite::new(::core::file!(), ::core::line!()),
                );
        };
    };
}
