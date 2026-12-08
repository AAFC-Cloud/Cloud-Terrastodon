use crate::CliCommand;
use crate::CliFamilyFuture;
use crate::RegisteredCliFamily;
use crate::RegisteredCliLeaf;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_registry::SharedFacetValue;
use facet_reflect::Peek;
use std::fmt;

/// A selected mount and its typed arguments.
pub struct ParsedCliFamily {
    // Keep the payload paired with the adapter that constructed it.
    registration: &'static RegisteredCliFamily,
    args: Box<dyn SharedFacetValue>,
}

impl ParsedCliFamily {
    pub(crate) fn new(
        registration: &'static RegisteredCliFamily,
        args: Box<dyn SharedFacetValue>,
    ) -> Self {
        Self { registration, args }
    }

    pub fn name(&self) -> &'static str {
        self.registration.name
    }

    pub fn peek(&self) -> Peek<'_, 'static> {
        self.args.as_ref().peek()
    }

    /// Borrow the selected leaf when it participates in shared CLI dispatch.
    pub fn registered_leaf(&self) -> eyre::Result<Option<&dyn CliCommand>> {
        match RegisteredCliLeaf::selected_value(self.peek())? {
            Some(value) => RegisteredCliLeaf::borrow_selected(value),
            None => Ok(None),
        }
    }

    pub fn invoke<'a>(&'a self, executor: &'a CloudTerrastodonExecutor) -> CliFamilyFuture<'a> {
        Box::pin(async move {
            match self.registered_leaf()? {
                Some(leaf) => leaf.invoke_terminal(executor).await,
                None => self.registration.invoke(self.peek(), executor).await,
            }
        })
    }
}

impl fmt::Debug for ParsedCliFamily {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParsedCliFamily")
            .field("name", &self.name())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CliFamily;
    use crate::CliOutput;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::ExecutionFuture;
    use eyre::Result;
    use facet::Facet;
    use facet::Shape;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    mod other_args {
        macro_rules! __attr {
            (@ns { $ns:path } subcommand { $field:tt : $ty:ty }) => {
                facet::Attr::new(Some("other_args"), "subcommand", &())
            };
            (@ns { $ns:path } alias { | $alias:literal }) => {
                facet::Attr::new(Some("other_args"), "alias", &$alias)
            };
        }
        pub(super) use __attr;
    }

    #[derive(Facet)]
    struct FixtureFamily {
        #[facet(other_args::subcommand, figue::named, default)]
        unrelated: bool,
        #[facet(flatten)]
        group: FixtureGroup,
    }

    #[derive(Facet)]
    struct FixtureGroup {
        #[facet(figue::subcommand, default)]
        command: Option<FixtureCommand>,
    }

    #[derive(Facet)]
    #[repr(u8)]
    enum FixtureCommand {
        #[facet(figue::alias = "registered", other_args::alias = "impostor")]
        Shared(FixtureSharedArgs),
        Family,
    }

    impl CliFamily for FixtureFamily {
        fn invoke_family<'a>(
            &'a self,
            _executor: &'a CloudTerrastodonExecutor,
        ) -> CliFamilyFuture<'a> {
            Box::pin(async { Ok(CliOutput::facet(false)) })
        }
    }

    #[derive(Facet)]
    struct FixtureSharedArgs {}

    impl CliCommand for FixtureSharedArgs {
        fn output_shape(&self) -> &'static Shape {
            bool::SHAPE
        }

        fn invoke<'a>(
            &'a self,
            _executor: &'a CloudTerrastodonExecutor,
        ) -> ExecutionFuture<'a, CliOutput> {
            Box::pin(async { Err(eyre::eyre!("terminal dispatch must use the terminal hook")) })
        }

        fn invoke_terminal<'a>(
            &'a self,
            _executor: &'a CloudTerrastodonExecutor,
        ) -> CliFamilyFuture<'a> {
            Box::pin(async { Ok(CliOutput::facet(true)) })
        }
    }

    cloud_terrastodon_registry::register_thing!(FixtureSharedArgs);
    crate::register_cli_leaf!(FixtureSharedArgs);
    static FAMILY: RegisteredCliFamily = RegisteredCliFamily::of::<FixtureFamily>("fixture", &[]);

    #[test]
    fn dispatch_uses_only_figue_attributes() -> Result<()> {
        let parsed = figue::from_slice::<FixtureFamily>(&["registered"]).into_result()?;
        let family = ParsedCliFamily::new(&FAMILY, Box::new(parsed.value));
        assert!(family.registered_leaf()?.is_some());
        assert!(
            figue::from_slice::<FixtureFamily>(&["impostor"])
                .into_result()
                .is_err()
        );
        Ok(())
    }

    #[tokio::test]
    async fn terminal_dispatches_the_registered_leaf_and_falls_back_to_the_family() -> Result<()> {
        assert!(RegisteredCliLeaf::agent_review_for_shape(FixtureSharedArgs::SHAPE)?.is_none());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                for (command, uses_leaf) in [
                    (Some(FixtureCommand::Shared(FixtureSharedArgs {})), true),
                    (Some(FixtureCommand::Family), false),
                    (None, false),
                ] {
                    let family = ParsedCliFamily::new(
                        &FAMILY,
                        Box::new(FixtureFamily {
                            unrelated: false,
                            group: FixtureGroup { command },
                        }),
                    );
                    let output = family.invoke(&executor).await?;
                    assert_eq!(*output.peek_facet().unwrap().get::<bool>()?, uses_leaf);
                }
                Ok(())
            })
            .await
    }
}
