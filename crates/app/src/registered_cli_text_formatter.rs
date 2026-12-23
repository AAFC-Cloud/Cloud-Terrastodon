use crate::CliOutput;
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

/// Orthogonal CLI-only text output renderer attached to an operation `Thing`.
pub struct RegisteredCliTextFormatter {
    operation_shape: &'static Shape,
    output_shape: &'static Shape,
    format: fn(Box<dyn Any + Send + Sync>) -> Result<CliOutput>,
}

impl fmt::Debug for RegisteredCliTextFormatter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegisteredCliTextFormatter")
            .field("operation", &describe_shape(self.operation_shape))
            .field("output", &describe_shape(self.output_shape))
            .finish_non_exhaustive()
    }
}

impl RegisteredCliTextFormatter {
    #[doc(hidden)]
    pub const fn new<Op, O>(format: fn(Box<dyn Any + Send + Sync>) -> Result<CliOutput>) -> Self
    where
        Op: Facet<'static> + 'static,
        O: Facet<'static> + Send + Sync + 'static,
    {
        Self {
            operation_shape: Op::SHAPE,
            output_shape: O::SHAPE,
            format,
        }
    }

    fn contracts() -> Result<&'static HashMap<&'static Shape, &'static Self>> {
        static CONTRACTS: LazyLock<Result<HashMap<&Shape, &RegisteredCliTextFormatter>>> =
            LazyLock::new(|| {
                let mut map = HashMap::new();
                for entry in registered_contracts::<RegisteredCliTextFormatter>() {
                    let (thing, formatter): (&Thing, &RegisteredCliTextFormatter) = entry?;
                    ensure!(
                        thing.shape.is_shape(formatter.operation_shape),
                        "CLI text formatter binds {}, but its contract targets {thing}",
                        describe_shape(formatter.operation_shape),
                    );
                    ensure!(
                        map.insert(thing.shape, formatter).is_none(),
                        "multiple CLI text formatters for {thing}"
                    );
                }
                Ok(map)
            });
        CONTRACTS.as_ref().map_err(|error| eyre!("{error:#}"))
    }

    pub fn for_shape(shape: &'static Shape) -> Result<Option<&'static Self>> {
        Ok(Self::contracts()?.get(shape).copied())
    }

    /// Format an operation's typed output using its registered text formatter when
    /// one exists, or fall back to standard Facet output otherwise.
    pub fn format_output<O>(operation_shape: &'static Shape, output: O) -> Result<CliOutput>
    where
        O: Facet<'static> + Send + Sync + 'static,
    {
        let Some(formatter) = Self::for_shape(operation_shape)? else {
            return Ok(CliOutput::facet(output));
        };
        ensure!(
            formatter.output_shape.is_shape(O::SHAPE),
            "CLI text formatter for {} expects {}, got {}",
            describe_shape(operation_shape),
            describe_shape(formatter.output_shape),
            describe_shape(O::SHAPE),
        );
        (formatter.format)(Box::new(output))
    }
}

/// Register an orthogonal custom text renderer for an `Operation` CLI leaf.
#[macro_export]
macro_rules! register_cli_text_formatter {
    ($op:ty, $output:ty, $formatter:path $(,)?) => {
        const _: () = {
            fn render(
                value: Box<dyn ::std::any::Any + Send + Sync>,
            ) -> ::eyre::Result<$crate::CliOutput> {
                match value.downcast::<$output>() {
                    Ok(output) => Ok($crate::CliOutput::facet_with_text(*output, $formatter)),
                    Err(_) => Err(::eyre::eyre!(
                        "CLI text formatter for {} received an unexpected output type",
                        ::std::any::type_name::<$op>()
                    )),
                }
            }

            #[$crate::__linkme::distributed_slice($crate::__registry::CONTRACT_REGISTRATION_POINTS)]
            #[linkme(crate = $crate::__linkme)]
            static CLI_TEXT_FORMATTER: $crate::__registry::ContractRegistration =
                $crate::__registry::ContractRegistration::of::<$op, _>(
                    &$crate::RegisteredCliTextFormatter::new::<$op, $output>(render),
                    $crate::__registry::RegistrationSite::new(::core::file!(), ::core::line!()),
                );
        };
    };
}
