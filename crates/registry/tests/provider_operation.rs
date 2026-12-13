use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::ExecutionFuture;
use cloud_terrastodon_registry::ProviderOperation;
use cloud_terrastodon_registry::RegisteredOperation;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_registry::register_operation;
use cloud_terrastodon_registry::register_thing;
use facet::Facet;
use teamy_cancellation::CancellationScope;
use teamy_cancellation::CancellationToken;

#[derive(Facet)]
struct Lookup {
    key: usize,
}

register_thing!(Lookup);
register_operation!(Lookup, provider);

impl ProviderOperation for Lookup {
    type Service = [u32];
    type Output = Option<u32>;
    type Error = eyre::Report;
    type Subspace = SingleActionSubspace;

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'a>(
        self,
        service: &'a Self::Service,
        _: &'a CancellationScope,
    ) -> ExecutionFuture<'a, Self::Output> {
        Box::pin(async move { Ok(service.get(self.key).copied()) })
    }
}

#[tokio::test]
async fn linked_contract_uses_the_providers_service_and_typed_output() -> eyre::Result<()> {
    let lookup = Lookup { key: 1 };
    let contract = RegisteredOperation::for_shape(Lookup::SHAPE)?.unwrap();
    assert!(contract.output_shape().is_shape(Option::<u32>::SHAPE));
    assert_eq!(
        lookup.proposed_action()?.transitive_effects(),
        [Effect::Read]
    );
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            assert_eq!(lookup.invoke(&[2, 3], &scope).await?, Some(3));
            Ok(())
        })
        .await
}
