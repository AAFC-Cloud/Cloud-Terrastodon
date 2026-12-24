use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;

macro_rules! management_operation {
    ($args:ty, $result:ty, $write:literal) => {
        impl Operation for $args {
            type Subspace = SingleActionSubspace;
            type Output = $result;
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

            fn subspace_spec(_: Self::Subspace) -> ActionSubspaceSpec {
                if $write {
                    ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
                } else {
                    ActionSubspaceSpec::leaf(&[Effect::Read])
                }
            }

            fn invoke<'a>(
                self,
                executor: CloudTerrastodonExecutor,
            ) -> ExecutionFuture<'a, Self::Output>
            where
                Self: 'a,
            {
                Box::pin(async move {
                    if $write {
                        let name =
                            cloud_terrastodon_registry::canonical_operation_name(Self::SHAPE);
                        eyre::ensure!(
                            executor
                                .active_permits()
                                .iter()
                                .any(|p| p.operation == name),
                            "mod changes require an affirmative operation permit"
                        );
                    }
                    tokio::task::spawn_blocking(move || self.run(false)).await?
                })
            }
        }
        cloud_terrastodon_registry::register_thing!($args);
        cloud_terrastodon_registry::register_operation!($args, cli);
    };
}

mod mod_args;
mod mod_command;
pub use mod_args::ModArgs;
mod mod_activate_cli;
mod mod_add_cli;
mod mod_deactivate_cli;
mod mod_discover_cli;
mod mod_event_cli;
mod mod_event_watch_cli;
mod mod_inspect_cli;
mod mod_list_cli;
mod mod_permit_cli;
mod mod_prune_cli;
mod mod_remove_cli;
mod mod_revoke_cli;
use cloud_terrastodon_ctmp::ModDescriptor;
use cloud_terrastodon_mods::InventoryRow;
use mod_activate_cli::ModActivateArgs;
pub use mod_add_cli::ModAddArgs;
use mod_deactivate_cli::ModDeactivateArgs;
use mod_discover_cli::ModDiscoverArgs;
use mod_event_cli::ModEventArgs;
use mod_event_watch_cli::ModEventWatchArgs;
use mod_inspect_cli::ModInspectArgs;
use mod_list_cli::ModListArgs;
use mod_permit_cli::ModPermitArgs;
use mod_prune_cli::ModPruneArgs;
use mod_remove_cli::ModRemoveArgs;
use mod_revoke_cli::ModRevokeArgs;

management_operation!(ModListArgs, Vec<InventoryRow>, false);
management_operation!(ModInspectArgs, ModDescriptor, false);
management_operation!(ModAddArgs, Vec<InventoryRow>, true);
management_operation!(ModDiscoverArgs, Vec<InventoryRow>, true);
management_operation!(ModPermitArgs, Vec<InventoryRow>, true);
management_operation!(ModActivateArgs, Vec<InventoryRow>, true);
management_operation!(ModDeactivateArgs, Vec<InventoryRow>, true);
management_operation!(ModRevokeArgs, Vec<InventoryRow>, true);
management_operation!(ModRemoveArgs, Vec<InventoryRow>, true);
management_operation!(ModPruneArgs, Vec<InventoryRow>, true);
mod mod_watch_cli;
pub use mod_watch_cli::ModWatchArgs;
