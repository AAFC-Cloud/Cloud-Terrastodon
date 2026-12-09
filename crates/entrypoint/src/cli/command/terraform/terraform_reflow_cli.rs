use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraDirectoryObjectsByIdsRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::legacy_request_subspace_ref;
use cloud_terrastodon_hcl::HclWriter;
use cloud_terrastodon_hcl::discovery::DiscoveryDepth;
use cloud_terrastodon_hcl::discovery::discover_hcl;
use cloud_terrastodon_hcl::reflow::HclReflower;
use cloud_terrastodon_hcl::reflow::HclUuidCollector;
use cloud_terrastodon_hcl::reflow::ReflowAzureDevOpsGitRepositoryInitializationAttributes;
use cloud_terrastodon_hcl::reflow::ReflowBlockDecorations;
use cloud_terrastodon_hcl::reflow::ReflowByBlockIdentifier;
use cloud_terrastodon_hcl::reflow::ReflowExpressionsUseImportedResourceBlocks;
use cloud_terrastodon_hcl::reflow::ReflowJsonAttributes;
use cloud_terrastodon_hcl::reflow::ReflowPrincipalIdComments;
use cloud_terrastodon_hcl::reflow::ReflowRemoveDefaultAttributes;
use cloud_terrastodon_pathing::Existy;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;
use tracing::debug;
use tracing::info;

/// Reflow generated Terraform source files.
#[derive(Facet, Debug, Clone)]
pub struct TerraformReflowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Run full reflow, including principal lookup and principal id comment insertion
    #[facet(figue::named, default = false)]
    pub full: bool,

    /// Keep obsolete files in the .trash directory instead of deleting them
    #[facet(figue::named, default = false)]
    pub keep_trash: bool,

    /// Write all reflowed HCL into a single Terraform file, defaulting to main.tf
    #[facet(figue::named, figue::label = "FILENAME")]
    pub single_file: Option<Option<PathBuf>>,

    /// Use the mixed dependency-aware layout instead of the default flat per-block layout
    #[facet(figue::named, default = false)]
    pub mixed: bool,

    #[facet(figue::positional, default = PathBuf::from("."))]
    pub source_dir: PathBuf,
    /// Recursively reflow source in subdirectories
    #[facet(figue::named, default = false)]
    pub recursive: bool,
}

impl Operation for TerraformReflowArgs {
    type Subspace = SingleActionSubspace;
    type Output = ();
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
        ActionSubspaceSpec::new(
            &[Effect::Read, Effect::Write],
            [legacy_request_subspace_ref::<
                EntraDirectoryObjectsByIdsRequest,
            >()],
        )
    }

    fn validate(&self) -> Result<(), Self::Error> {
        TerraformReflowArgs::validate(self)
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            self.validate()?;
            let mut hcl = discover_hcl(&self.source_dir, self.discovery_depth()).await?;
            let old_paths = hcl.keys().cloned().collect::<HashSet<_>>();
            let single_file_path = self
                .single_file_arg()
                .map(|single_file| self.resolve_single_file_path(single_file));
            let authentication = if self.full {
                Some(self.authentication.resolve(&executor).await?)
            } else {
                None
            };

            info!(count = hcl.len(), "Discovered HCL files for reflowing");
            let mut reflowers: Vec<Box<dyn HclReflower>> = vec![
                Box::new(ReflowJsonAttributes),
                Box::new(ReflowAzureDevOpsGitRepositoryInitializationAttributes),
                Box::new(ReflowRemoveDefaultAttributes),
                Box::new(ReflowByBlockIdentifier::new(single_file_path, self.mixed)),
                Box::new(ReflowExpressionsUseImportedResourceBlocks::default()),
                Box::new(ReflowBlockDecorations),
            ];
            let principal_ids = if self.full {
                HclUuidCollector::collect(&hcl)
            } else {
                Vec::new()
            };
            if let Some(authentication) = authentication
                && !principal_ids.is_empty()
            {
                info!("Fetching principals");
                let principals = EntraDirectoryObjectsByIdsRequest {
                    ids: principal_ids,
                    authentication,
                }
                .execute(&executor)
                .await?;
                reflowers.insert(
                    3,
                    Box::new(ReflowPrincipalIdComments::from_directory_objects(
                        principals.iter().map(|principal| principal.as_ref()),
                    )),
                );
            }
            let cancellation = executor.cancellation();
            for mut reflower in reflowers {
                cancellation.bail_if_cancelled()?;
                hcl = cancellation
                    .cancellable_scope(|_| reflower.reflow(hcl))
                    .await?;
            }
            let new_paths = hcl.keys().cloned().collect::<HashSet<_>>();

            info!(count = hcl.len(), "Reflowed HCL files");
            for (path, contents) in hcl {
                debug!(path=%path.display(), "Writing reflowed HCL file");
                HclWriter::new(path)
                    // .format_on_write()
                    .overwrite(contents, cancellation)
                    .await?;
            }

            let removed_paths = old_paths.difference(&new_paths);
            for path in removed_paths {
                if self.keep_trash {
                    let trash_dir = self.source_dir.join(".trash");
                    info!(path=%path.display(), trash_dir=%trash_dir.display(), "Moving obsolete HCL file to trash");
                    let path_relative_to_source_dir = path.strip_prefix(&self.source_dir)?;
                    let base_new_path = trash_dir.join(path_relative_to_source_dir);
                    base_new_path.ensure_parent_dir_exists().await?;

                    // while new path exists, suffix with a number
                    let mut candidate = base_new_path.clone();
                    if candidate.exists_async().await? {
                        let parent = candidate.parent().ok_or(eyre::eyre!(
                            "Could not determine parent for {}",
                            candidate.display()
                        ))?;
                        let stem = candidate
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let extension = candidate
                            .extension()
                            .map(|s| s.to_string_lossy().to_string());
                        let mut suffix = 1u32;
                        loop {
                            let new_name = match &extension {
                                Some(ext) => format!("{}_{}.{}", stem, suffix, ext),
                                None => format!("{}_{}", stem, suffix),
                            };
                            let next_candidate = parent.join(new_name);
                            if !next_candidate.exists_async().await? {
                                candidate = next_candidate;
                                break;
                            }
                            suffix = suffix.saturating_add(1);
                        }
                    }

                    tokio::fs::rename(path, candidate).await?;
                } else {
                    info!(path=%path.display(), "Deleting obsolete HCL file");
                    tokio::fs::remove_file(path).await?;
                }
            }

            Ok(())
        })
    }
}

impl TerraformReflowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<()> {
        self.execute(executor).await
    }

    fn discovery_depth(&self) -> DiscoveryDepth {
        if self.recursive {
            DiscoveryDepth::Recursive
        } else {
            DiscoveryDepth::Shallow
        }
    }

    fn validate(&self) -> Result<()> {
        if self.mixed && self.single_file.is_some() {
            eyre::bail!("--mixed cannot be used with --single-file");
        }
        Ok(())
    }

    fn single_file_arg(&self) -> Option<&Path> {
        match self.single_file.as_ref() {
            Some(Some(path)) => Some(path.as_path()),
            Some(None) => Some(Path::new("main.tf")),
            None => None,
        }
    }

    fn resolve_single_file_path(&self, single_file: &Path) -> PathBuf {
        if single_file.is_absolute() {
            single_file.to_path_buf()
        } else {
            self.source_dir.join(single_file)
        }
    }
}

async fn prepare_terraform_reflow(
    args: &mut TerraformReflowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    if !args.full {
        return Ok(None);
    }
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(TerraformReflowArgs);
cloud_terrastodon_registry::register_operation!(
    TerraformReflowArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    TerraformReflowArgs,
    prepare_terraform_reflow
);

#[cfg(test)]
mod tests {
    use super::*;
    use facet::Facet;

    #[derive(Facet, Debug)]
    struct ParseArgs {
        #[facet(flatten)]
        args: TerraformReflowArgs,
    }

    fn parse_args(args: &[&str]) -> eyre::Result<TerraformReflowArgs> {
        let parsed: ParseArgs = figue::from_slice(args)
            .into_result()
            .expect("synthetic CLI arguments should parse")
            .get();
        parsed.args.validate()?;
        Ok(parsed.args)
    }

    #[test]
    fn parses_single_file_flag_without_value_as_main_tf() {
        let args = parse_args(&["--single-file"]).unwrap();

        assert_eq!(args.single_file, Some(None));
    }

    #[test]
    fn parses_single_file_flag_with_value() {
        let args = parse_args(&["--single-file", "merged.tf"]).unwrap();

        assert_eq!(args.single_file, Some(Some(PathBuf::from("merged.tf"))));
    }

    #[test]
    fn parses_mixed_flag() {
        let args = parse_args(&["--mixed"]).unwrap();

        assert!(args.mixed);
    }

    #[test]
    fn rejects_mixed_with_single_file() {
        assert!(parse_args(&["--mixed", "--single-file"]).is_err());
    }

    #[test]
    fn defaults_to_flat_layout() {
        let args = parse_args(&[]).unwrap();

        assert!(!args.mixed);
    }
}
