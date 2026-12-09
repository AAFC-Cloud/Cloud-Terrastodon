use super::arena_query_context::ArenaQueryContext;
use super::breadcrumbs::Breadcrumbs;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::DiscoveryPlan;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::RegisteredShape;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_registry_execution::Function;
use cloud_terrastodon_registry_execution::known_functions;
use facet::Facet;
use facet::Shape;
use std::collections::HashSet;

/// Inspect the existing object pool and produce an offline discovery graph.
///
/// `inputs` is the same composable query used by explorer tabs and JSON export.
/// Only shapes of actual ready values selected by that query become seeds;
/// registering a type or declaring a missing request field does not supply it.
/// The resulting graph describes possible work. It never invokes cloud APIs,
/// defaults, arbitrary generators, or conversions, and holds no value bindings
/// or promises that the pool will remain unchanged for a later execution.
#[derive(Clone, Debug, Facet)]
pub(crate) struct DiscoveryPlanRequest {
    pub targets: Vec<RegisteredShape>,
    /// Defaults to the pool's ordinary unfiltered ready-value query.
    #[facet(default)]
    pub inputs: Breadcrumbs,
}

impl DiscoveryPlanRequest {
    /// Keep the engine capability and catalog explicit for non-UI callers and
    /// offline tests. Executing the request uses the installed host context.
    pub(crate) async fn run(
        self,
        context: ArenaQueryContext,
        functions: Vec<Function>,
        cancellation: &CancellationScope,
    ) -> eyre::Result<DiscoveryPlan> {
        let session = context.open_export(self.inputs).await?;
        let mut seeds = HashSet::new();
        loop {
            cancellation.bail_if_cancelled()?;
            let batch = session.next_shape_batch(256).await?;
            seeds.extend(batch.shapes);
            if batch.complete {
                break;
            }
        }
        session.complete().await?;
        cancellation.bail_if_cancelled()?;
        DiscoveryPlan::build(
            functions.into_iter().map(|function| function.descriptor()),
            seeds,
            self.targets.iter().map(|target| target.shape()),
            cancellation,
        )
    }
}

impl Operation for DiscoveryPlanRequest {
    type Subspace = SingleActionSubspace;
    type Output = DiscoveryPlan;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
        Self::Output: 'a,
        Self::Error: 'a,
    {
        Box::pin(async move {
            // Resolve the host capability when polled, after the invocation
            // host installs it. No new cancellation root or ambient auth lookup.
            self.run(
                ArenaQueryContext::current()?,
                known_functions().iter().collect(),
                executor.cancellation(),
            )
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(DiscoveryPlanRequest);
cloud_terrastodon_registry::register_operation!(DiscoveryPlanRequest);

#[cfg(test)]
mod tests {
    use super::super::arena::Arena;
    use super::super::breadcrumb::Breadcrumb;
    use super::super::explorer_engine::ExplorerEngine;
    use super::*;
    use cloud_terrastodon_command::CancellationToken;
    use cloud_terrastodon_execution::ExecutableRequest;
    use cloud_terrastodon_registry::RuntimeValue;

    #[derive(Clone, Debug, Facet)]
    struct Auth;

    #[derive(Clone, Debug, Facet)]
    struct Inventory;

    #[derive(Facet)]
    struct InventoryRequest {
        auth: Auth,
    }

    impl ExecutableRequest for InventoryRequest {
        type Output = Inventory;
        type Error = eyre::Report;

        fn run<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
        where
            Self: 'a,
            Self::Output: 'a,
            Self::Error: 'a,
        {
            panic!("offline planning must never execute an inventory request")
        }
    }

    cloud_terrastodon_registry_execution::register_executable_request!(InventoryRequest => Inventory, effects = [Read]);

    #[tokio::test]
    async fn plan_uses_only_ready_values_selected_by_its_input_query() -> eyre::Result<()> {
        CancellationToken::new()
            .with_async_scope(|cancellation| async move {
                for (filter, reachable) in [("Auth", true), ("Inventory", false)] {
                    let mut arena = Arena::default();
                    arena.insert_ready(RuntimeValue::from_box(Box::new(Auth))?)?;
                    arena.reserve_builder()?;
                    let engine = ExplorerEngine::new(arena);
                    let (context, inbox) = ArenaQueryContext::channel(4);
                    let request = DiscoveryPlanRequest {
                        targets: vec![RegisteredShape::from_shape(Inventory::SHAPE)],
                        inputs: Breadcrumbs::new(vec![Breadcrumb::ShapeFilter {
                            included_shapes: vec![filter.to_owned()],
                        }]),
                    };
                    let client = request.run(
                        context,
                        vec![InventoryRequest::REGISTERED_EXECUTABLE_REQUEST],
                        &cancellation,
                    );
                    let (_, plan) = tokio::join!(
                        async {
                            engine
                                .run(inbox)
                                .await
                                .expect("synthetic engine should finish")
                        },
                        client
                    );
                    let plan = plan?;
                    assert_eq!(
                        plan.nodes
                            .iter()
                            .find(|node| node.target)
                            .unwrap()
                            .reachable,
                        reachable
                    );
                    assert_eq!(
                        plan.nodes
                            .iter()
                            .any(|node| node.seed && node.label == "Auth"),
                        reachable
                    );
                }
                Ok(())
            })
            .await
    }
}
