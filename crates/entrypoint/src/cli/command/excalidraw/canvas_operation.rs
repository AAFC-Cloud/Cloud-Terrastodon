//! Canvas leaves use the normal reflected operation boundary. The same
//! effect declaration determines both the registry contract and whether a
//! dispatched filesystem mutation must complete before cancellation.

macro_rules! register_canvas_operation {
    ($args:ty, $output:ty, [$($effect:ident),*]) => {
        const _: () = {
            use cloud_terrastodon_app::CliOutput;
            use cloud_terrastodon_execution::CloudTerrastodonExecutor;
            use cloud_terrastodon_execution::ExecutableRequest;
            use cloud_terrastodon_execution::ExecutionFuture;
            use cloud_terrastodon_execution::Operation;
            use cloud_terrastodon_execution::Peek;
            use cloud_terrastodon_registry::ActionSubspaceSpec;
            use cloud_terrastodon_registry::Effect;
            use cloud_terrastodon_registry::SingleActionSubspace;
            use facet::Shape;

            const EFFECTS:&[Effect] = &[$(Effect::$effect),*];

            impl $args {
                pub async fn invoke(self, executor:&CloudTerrastodonExecutor) -> Result<CliOutput> {
                    Ok(CliOutput::facet(self.execute(executor).await?))
                }
            }

            impl Operation for $args {
                type Subspace = SingleActionSubspace;
                type Output = $output;
                type Error = eyre::Report;
                const OPERATION_SHAPE:&'static Shape = Self::SHAPE;

                fn inspect_arguments<F,R>(&self,inspect:F) -> R where F:FnOnce(Peek<'_,'_>)->R {
                    inspect(Peek::new(self))
                }

                fn subspace(&self) -> Self::Subspace { SingleActionSubspace::Default }

                fn subspace_spec(_subspace:Self::Subspace) -> ActionSubspaceSpec {
                    ActionSubspaceSpec::leaf(EFFECTS)
                }

                fn invoke<'a>(self,executor:CloudTerrastodonExecutor) -> ExecutionFuture<'a,Self::Output>
                where Self:'a {
                    Box::pin(async move {
                        let store = CanvasStore::app_home()
                            .for_account(executor.account_scope().map(|scope| scope.account_id()));
                        let work = move |scope:CancellationScope| async move {
                            tokio::task::spawn_blocking(move ||self.perform(&store,&scope)).await?
                        };
                        let scope = executor.cancellation();
                        if EFFECTS.contains(&Effect::Write) {
                            scope.deferred("saving local canvas data", |protected|work(protected.clone())).await
                        } else {
                            work(scope.clone()).await
                        }
                    })
                }
            }

            cloud_terrastodon_registry::register_thing!($args);
            cloud_terrastodon_registry::register_operation!($args,cli);
        };
    };
}

pub(super) use register_canvas_operation;
