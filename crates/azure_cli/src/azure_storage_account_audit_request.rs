use crate::AzureStorageAccountAuditFinding;
use crate::AzureStorageAccountAuditInconclusiveReason;
use crate::AzureStorageAccountAuditReport;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure::AzureStorageAccount;
use cloud_terrastodon_azure::AzureStorageAccountBlobContainer;
use cloud_terrastodon_azure::AzureStorageAccountBlobContainerListRequest;
use cloud_terrastodon_azure::AzureStorageAccountBlobContainerPublicAccess;
use cloud_terrastodon_azure::AzureStorageAccountKind;
use cloud_terrastodon_azure::AzureStorageAccountListRequest;
use cloud_terrastodon_command::CancellationErrorExt;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CacheInvalidatableRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ConcurrentIteratorExt;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::sync::Arc;

/// Find accounts permitting anonymous blob access without any public containers.
///
/// [Account and container access settings](https://learn.microsoft.com/en-us/azure/storage/blobs/anonymous-read-access-prevent#about-anonymous-read-access)
/// are evaluated independently of network restrictions. This reads management-plane
/// inventories, not blob contents or anonymous endpoints (including static websites).
/// Missing settings and failed inventories remain inconclusive. An empty, successfully
/// enumerated account qualifies; a partially enumerated account never does.
#[derive(Debug, Arbitrary, Facet)]
pub struct AzureStorageAccountAuditRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl AzureStorageAccountAuditRequest {
    pub fn evaluate(
        account: Arc<AzureStorageAccount>,
        containers: eyre::Result<Vec<Arc<AzureStorageAccountBlobContainer>>>,
        cancellation: &CancellationScope,
    ) -> eyre::Result<Option<AzureStorageAccountAuditFinding>> {
        if matches!(account.kind, AzureStorageAccountKind::FileStorage)
            || account.properties.allow_blob_public_access == Some(false)
        {
            return Ok(None);
        }
        if account.properties.allow_blob_public_access.is_none() {
            return Ok(Some(AzureStorageAccountAuditFinding::Inconclusive {
                account,
                reason: AzureStorageAccountAuditInconclusiveReason::MissingAccountSetting,
            }));
        }
        let containers = match containers {
            Ok(containers) => containers,
            Err(error) if error.is_cancellation() => return Err(error),
            Err(error) => {
                return Ok(Some(AzureStorageAccountAuditFinding::Inconclusive {
                    account,
                    reason: AzureStorageAccountAuditInconclusiveReason::ContainerInventoryFailed {
                        error: format!("{error:#}"),
                    },
                }));
            }
        };
        let mut has_public_container = false;
        for container in &containers {
            cancellation.bail_if_cancelled()?;
            if container.id.storage_account_id != account.id {
                return Ok(Some(AzureStorageAccountAuditFinding::Inconclusive {
                    account,
                    reason: AzureStorageAccountAuditInconclusiveReason::ForeignContainer {
                        container_id: container.id.clone(),
                    },
                }));
            }
            if container.properties.deleted == Some(true) {
                return Ok(Some(AzureStorageAccountAuditFinding::Inconclusive {
                    account,
                    reason: AzureStorageAccountAuditInconclusiveReason::DeletedContainer {
                        container_id: container.id.clone(),
                    },
                }));
            }
            match &container.properties.public_access {
                AzureStorageAccountBlobContainerPublicAccess::None => {}
                AzureStorageAccountBlobContainerPublicAccess::Blob
                | AzureStorageAccountBlobContainerPublicAccess::Container => {
                    has_public_container = true
                }
                AzureStorageAccountBlobContainerPublicAccess::Unknown(value) => {
                    return Ok(Some(AzureStorageAccountAuditFinding::Inconclusive {
                        account,
                        reason:
                            AzureStorageAccountAuditInconclusiveReason::UnknownContainerAccess {
                                container_id: container.id.clone(),
                                value: value.clone(),
                            },
                    }));
                }
            }
        }
        if has_public_container {
            Ok(None)
        } else {
            Ok(Some(
                AzureStorageAccountAuditFinding::UnusedAnonymousAccess {
                    account,
                    containers,
                },
            ))
        }
    }
}

impl CacheInvalidatableRequest for AzureStorageAccountAuditRequest {
    fn invalidate<'a>(&'a self, executor: &'a CloudTerrastodonExecutor) -> ExecutionFuture<'a, ()> {
        Box::pin(async move {
            // Discover current account identities from a refreshed inventory before
            // clearing their separate container-page branches. Request owners select
            // their own keys; unrelated tenants and other ARM reads stay untouched.
            let accounts = AzureStorageAccountListRequest {
                authentication: self.authentication,
            }
            .execute(executor)
            .with_invalidation(true)
            .await?;
            accounts
                .into_iter()
                .filter(|account| !matches!(account.kind, AzureStorageAccountKind::FileStorage))
                .map_concurrent(executor, 16.try_into()?, async |child, account| {
                    AzureStorageAccountBlobContainerListRequest {
                        authentication: self.authentication,
                        storage_account_id: Cow::Borrowed(&account.id),
                    }
                    .invalidate(&child)
                    .await
                })
                .await?;
            Ok(())
        })
    }
}

impl Operation for AzureStorageAccountAuditRequest {
    type Subspace = SingleActionSubspace;
    type Output = AzureStorageAccountAuditReport;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = <Self as Facet<'_>>::SHAPE;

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
        ActionSubspaceSpec::new(
            &[],
            [
                action_subspace_ref::<AzureStorageAccountListRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureStorageAccountBlobContainerListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            let accounts = AzureStorageAccountListRequest {
                authentication: self.authentication,
            }
            .execute(&executor)
            .await?;
            let accounts_observed = accounts.len();
            let observations = accounts
                .into_iter()
                .map_concurrent(&executor, 16.try_into()?, async |child, account| {
                    let containers = if account.properties.allow_blob_public_access == Some(true)
                        && !matches!(account.kind, AzureStorageAccountKind::FileStorage)
                    {
                        AzureStorageAccountBlobContainerListRequest {
                            authentication: self.authentication,
                            storage_account_id: Cow::Borrowed(&account.id),
                        }
                        .execute(&child)
                        .await
                    } else {
                        Ok(Vec::new())
                    };
                    // Cancellation must abort the audit, not become an ordinary
                    // inconclusive account finding while other work continues.
                    child.cancellation().bail_if_cancelled()?;
                    Self::evaluate(account, containers, child.cancellation())
                })
                .await?;
            Ok(AzureStorageAccountAuditReport {
                accounts_observed,
                findings: observations.into_iter().flatten().collect(),
            })
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureStorageAccountAuditRequest);
cloud_terrastodon_registry::register_operation!(AzureStorageAccountAuditRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureStorageAccountAuditRequest);
