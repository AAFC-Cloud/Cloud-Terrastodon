use std::any::Any;

/// An operation's invocation adapter, registered against its argument shape.
/// Consumers select the adapter for their invocation boundary.
pub struct RegisteredOperation {
    adapter: &'static (dyn Any + Sync),
}

impl RegisteredOperation {
    pub const fn new(adapter: &'static (dyn Any + Sync)) -> Self {
        Self { adapter }
    }

    pub fn adapter<T: Any + Sync>(&self) -> Option<&'static T> {
        let adapter: &'static dyn Any = self.adapter;
        adapter.downcast_ref()
    }
}

/// Register an operation for an independently registered argument shape.
/// `cli` adds a Figue adapter and explicit shell approval policy. The default
/// form exposes a typed SDK operation to runtime discovery and invocation.
#[macro_export]
macro_rules! register_operation {
    ($args:ty, cli { ask_by_default: $ask:expr, read_only_usage: $usage:expr $(,)? } $(,)?) => {
        const _: () = {
            fn possible_effects() -> &'static [$crate::Effect] {
                static EFFECTS: ::std::sync::LazyLock<Vec<$crate::Effect>> =
                    ::std::sync::LazyLock::new(|| {
                        <&$args as ::cloud_terrastodon_execution::Operation>::describe(None)
                            .effects()
                    });
                EFFECTS.as_slice()
            }

            static ADAPTER: ::cloud_terrastodon_app::RegisteredCliLeaf =
                ::cloud_terrastodon_app::RegisteredCliLeaf::for_operation::<$args, _>(
                    possible_effects,
                    $ask,
                    $usage,
                );
    $crate::register_operation!(@contract $args, &ADAPTER);
        };
    };
    ($request:ty $(,)?) => {
        const _: () = {
            fn possible_effects() -> &'static [$crate::Effect] {
                static EFFECTS: ::std::sync::LazyLock<Vec<$crate::Effect>> =
                    ::std::sync::LazyLock::new(|| {
                        let effects =
                            <$request as ::cloud_terrastodon_execution::Operation>::describe(None)
                                .effects();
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
            static ADAPTER: ::cloud_terrastodon_registry_execution::RuntimeFunction =
                ::cloud_terrastodon_registry_execution::RuntimeFunction::for_operation::<$request>(
                    possible_effects,
                    $crate::RegistrationSite::new(file!(), line!()),
                );

            #[$crate::distributed_slice($crate::KNOWN_FUNCTION_DESCRIPTORS)]
            static DESCRIPTOR: &$crate::FunctionDescriptor = ADAPTER.descriptor();

            impl $request {
                /// The linked descriptor used by runtime verification.
                pub const REGISTERED_EXECUTABLE_REQUEST:
                    ::cloud_terrastodon_registry_execution::Function =
                    ::cloud_terrastodon_registry_execution::Function::Runtime(&ADAPTER);
            }
    $crate::register_operation!(@contract $request, &ADAPTER);
        };
    };
    (@contract $arguments:ty, $adapter:expr) => {
        #[$crate::distributed_slice($crate::CONTRACT_REGISTRATION_POINTS)]
        static OPERATION: $crate::ContractRegistration =
            $crate::ContractRegistration::of::<$arguments, _>(
                &$crate::RegisteredOperation::new($adapter),
                $crate::RegistrationSite::new(file!(), line!()),
            );
    };
}
