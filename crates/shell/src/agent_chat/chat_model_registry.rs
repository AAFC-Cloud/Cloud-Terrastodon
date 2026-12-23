use super::ChatModelBackend;
use super::ChatModelInventory;
use super::ChatModelSelector;
use super::CtmpChatModelBackend;
use super::OllamaChatModelBackend;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_mods::Store;
use cloud_terrastodon_ollama_types::OllamaModelName;
use eyre::Result;
use eyre::eyre;

/// Resolves chat model selectors to either built-in Ollama or active CTMP v3 model backends.
pub struct ChatModelRegistry;

impl ChatModelRegistry {
    /// Discover every active foreign CTMP mod advertising [`cloud_terrastodon_ctmp::ModelBackendRoutes`].
    pub fn discover_ctmp_backends() -> Result<Vec<CtmpChatModelBackend>> {
        if !crate::host_catalogue_enabled() {
            return Ok(Vec::new());
        }
        let store = crate::mod_store()?;
        let epoch = Store::generation();
        let stamp = store.catalogue_stamp()?;
        let snapshot = store.snapshot()?;
        let mut backends = Vec::new();
        for (build, descriptor) in snapshot.foreign() {
            let Some(routes) = descriptor.model_backend_routes() else {
                continue;
            };
            backends.push(CtmpChatModelBackend::new(
                build.key(&descriptor.id),
                epoch,
                stamp,
                build.clone(),
                descriptor.clone(),
                routes,
            ));
        }
        backends.sort_by(|left, right| left.mod_id.cmp(&right.mod_id));
        Ok(backends)
    }

    /// Query every active CTMP v3 model backend for its advertised models, keeping
    /// per-provider errors isolated so healthy providers remain selectable.
    pub async fn list_ctmp_models(
        executor: &CloudTerrastodonExecutor,
        refresh: bool,
    ) -> Result<ChatModelInventory> {
        let backends = Self::discover_ctmp_backends()?;
        let mut inventory = ChatModelInventory::default();
        for backend in backends {
            executor.cancellation().bail_if_cancelled()?;
            match backend.list_models(executor, refresh).await {
                Ok(mut models) => inventory.models.append(&mut models),
                Err(error) => inventory.failures.push((backend.mod_id, error)),
            }
        }
        inventory
            .models
            .sort_by(|left, right| left.selector.cmp(&right.selector));
        Ok(inventory)
    }

    /// Resolve a persisted chat model selector to its concrete [`ChatModelBackend`].
    pub fn resolve_backend(model: &OllamaModelName) -> Result<Box<dyn ChatModelBackend>> {
        match ChatModelSelector::parse(model)? {
            ChatModelSelector::Ollama(_) => Ok(Box::new(OllamaChatModelBackend::local()?)),
            ChatModelSelector::Ctmp { mod_id, .. } => {
                if !crate::host_catalogue_enabled() {
                    eyre::bail!(
                        "CTMP model backend `{mod_id}` requires an active host mod catalogue"
                    );
                }
                let store = crate::mod_store()?;
                let epoch = Store::generation();
                let stamp = store.catalogue_stamp()?;
                let snapshot = store.snapshot()?;
                for (build, descriptor) in snapshot.foreign() {
                    if descriptor.id != mod_id {
                        continue;
                    }
                    let routes = descriptor.model_backend_routes().ok_or_else(|| {
                        eyre!(
                            "Active mod `{mod_id}` does not implement the CTMP model backend contract"
                        )
                    })?;
                    return Ok(Box::new(CtmpChatModelBackend::new(
                        build.key(&descriptor.id),
                        epoch,
                        stamp,
                        build.clone(),
                        descriptor.clone(),
                        routes,
                    )));
                }
                if let Some(row) = snapshot.rows.iter().find(|row| row.id == mod_id) {
                    let reason = row.issue.as_deref().unwrap_or("disabled");
                    eyre::bail!(
                        "CTMP model backend `{mod_id}` is {reason}. Open Mods to permit and activate it."
                    );
                }
                eyre::bail!(
                    "CTMP model backend `{mod_id}` is not installed or active. Open Mods to install and permit it."
                );
            }
        }
    }
}
