//! Canvas leaves share the reflected operation boundary. A linked scope
//! admits the blocking job. Each operation protects just its required writes.

macro_rules! register_canvas_operation {
    ($args:ty, $output:ty, [$($effect:ident),*]) => {
        const _: () = {
            use cloud_terrastodon_app::CliOutput;
            use cloud_terrastodon_command::CancellationScope;
            use cloud_terrastodon_excalidraw::CanvasStore;
            use cloud_terrastodon_execution::CloudTerrastodonExecutor;
            use cloud_terrastodon_execution::ExecutableRequest;
            use cloud_terrastodon_execution::ExecutionFuture;
            use cloud_terrastodon_execution::Operation;
            use cloud_terrastodon_execution::Peek;
            use cloud_terrastodon_registry::ActionSubspaceSpec;
            use cloud_terrastodon_registry::Effect;
            use cloud_terrastodon_registry::SingleActionSubspace;
            use eyre::Report;
            use eyre::Result;
            use facet::Facet;
            use facet::Shape;
            use tokio::task::spawn_blocking;

            const EFFECTS: &[Effect] = &[$(Effect::$effect),*];

            impl $args {
                pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
                    Ok(CliOutput::facet(self.execute(executor).await?))
                }
            }

            impl Operation for $args {
                type Subspace = SingleActionSubspace;
                type Output = $output;
                type Error = Report;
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
                    ActionSubspaceSpec::leaf(EFFECTS)
                }

                fn invoke<'a>(
                    self,
                    executor: CloudTerrastodonExecutor,
                ) -> ExecutionFuture<'a, Self::Output>
                where
                    Self: 'a,
                {
                    Box::pin(async move {
                        let store = CanvasStore::app_home()
                            .for_account(executor.account_scope().map(|scope| scope.account_id()));
                        let scope = executor.cancellation().clone();
                        spawn_blocking(move || {
                            scope.with_scope(|child: CancellationScope| self.perform(&store, &child))
                        })
                        .await?
                    })
                }
            }

            cloud_terrastodon_registry::register_thing!($args);
            cloud_terrastodon_registry::register_operation!($args, cli);
        };
    };
}

pub(super) use register_canvas_operation;
