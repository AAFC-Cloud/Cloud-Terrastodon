use crate::PipelineInput;
use crate::PipelinePlanner;
use crate::PipelineStagePlan;
use cloud_terrastodon_registry::registered_contracts;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use facet_reflect::Peek;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Bind a registered planning contract to its command arguments.
pub struct RegisteredPipelinePlanner {
    shape: &'static Shape,
    plan: fn(Peek<'_, 'static>, PipelineInput) -> Result<PipelineStagePlan>,
}

impl RegisteredPipelinePlanner {
    pub const fn of<T: Facet<'static> + PipelinePlanner>() -> Self {
        Self {
            shape: T::SHAPE,
            plan: |args, input| args.get::<T>()?.plan(input),
        }
    }

    pub(crate) fn for_shape(shape: &'static Shape) -> Result<Option<&'static Self>> {
        static CATALOGUE: LazyLock<Result<HashMap<&Shape, &RegisteredPipelinePlanner>>> =
            LazyLock::new(|| {
                let mut catalogue = HashMap::new();
                for entry in registered_contracts::<RegisteredPipelinePlanner>() {
                    let (thing, planner) = entry?;
                    ensure!(
                        thing.shape.is_shape(planner.shape),
                        "pipeline planner binds the wrong arguments for {thing}"
                    );
                    ensure!(
                        catalogue.insert(thing.shape, planner).is_none(),
                        "multiple pipeline planners for {thing}"
                    );
                }
                Ok(catalogue)
            });
        Ok(CATALOGUE
            .as_ref()
            .map_err(|error| eyre!("{error:#}"))?
            .get(shape)
            .copied())
    }

    pub(crate) fn plan(
        &self,
        args: Peek<'_, 'static>,
        input: PipelineInput,
    ) -> Result<PipelineStagePlan> {
        (self.plan)(args, input)
    }
}

/// Register the planning capability of an independently registered command type.
#[macro_export]
macro_rules! register_pipeline_planner {
    ($args:ty) => {
        const _: () = {
            static PLANNER: $crate::RegisteredPipelinePlanner =
                $crate::RegisteredPipelinePlanner::of::<$args>();
            #[cloud_terrastodon_registry::distributed_slice(
                cloud_terrastodon_registry::CONTRACT_REGISTRATION_POINTS
            )]
            static CONTRACT: cloud_terrastodon_registry::ContractRegistration =
                cloud_terrastodon_registry::ContractRegistration::of::<$args, _>(
                    &PLANNER,
                    cloud_terrastodon_registry::RegistrationSite::new(file!(), line!()),
                );
        };
    };
}
