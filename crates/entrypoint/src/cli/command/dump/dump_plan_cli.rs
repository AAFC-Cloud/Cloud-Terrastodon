use super::dump_plan_report::DumpPlanReport;
use super::dump_plan_session::DumpPlanSession;
use super::dump_plan_subspace::DumpPlanSubspace;
use super::dump_planner::DumpPlanner;
use super::output::write_dump_plan;
use crate::cli::command::excalidraw::ExcalidrawInteractiveSession;
use arbitrary::Arbitrary;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::ExcalidrawScene;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::known_things;
use cloud_terrastodon_registry_execution::known_functions;
use eyre::Context;
use eyre::OptionExt;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

/// Plan potential read-only request chains without resolving credentials or calling APIs.
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct DumpPlanArgs {
    /// Authentication mechanism modeled in the offline plan; no credentials are acquired.
    #[facet(figue::named, default)]
    pub auth_source: AuthSource,
    /// Explicit Azure DevOps organization URL or cloud organization name.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: Option<AzureDevOpsOrganizationUrl>,
    /// Explicit Azure tenant ID to include Azure resource/identity inventory.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantId>,
    /// Desired registry type name, repeated for each target (for example AzureDevOpsProject).
    #[facet(figue::named)]
    pub target: Vec<String>,
    /// Write an editable Excalidraw request graph to this file.
    #[facet(figue::named)]
    pub diagram: Option<PathBuf>,
    /// Edit targets in the terminal and update the diagram until Q/Esc or Ctrl-C.
    /// Requires --diagram. Q/Esc emits the final report; Ctrl-C cancels.
    #[facet(figue::named, default)]
    pub interactive: bool,
}

cloud_terrastodon_registry::register_thing!(DumpPlanArgs);
cloud_terrastodon_registry::register_arbitrary!(DumpPlanArgs);

impl DumpPlanArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        if self.interactive {
            let (planner, report, targets) = self.build_plan(cancellation)?;
            let path = report
                .diagram
                .clone()
                .ok_or_eyre("interactive planning requires a diagram path")?;
            let planning = DumpPlanSession::new(planner, report, targets);
            let mut session =
                ExcalidrawInteractiveSession::open_plan(path, planning, cancellation).await?;
            session.run(cancellation).await?;
            return Ok(CliOutput::facet_with_text(
                session
                    .into_plan_report()
                    .ok_or_eyre("interactive session did not retain its planning report")?,
                write_dump_plan,
            ));
        }
        Ok(CliOutput::facet_with_text(
            self.invoke_noninteractive(cancellation)?,
            write_dump_plan,
        ))
    }

    fn build_plan(
        &self,
        cancellation: &CancellationScope,
    ) -> Result<(DumpPlanner, DumpPlanReport, Vec<String>)> {
        ensure!(
            self.interactive || !self.target.is_empty(),
            "provide at least one --target type name"
        );
        ensure!(
            !self.interactive || self.diagram.is_some(),
            "--interactive requires --diagram for the rendered plan"
        );
        ensure!(
            self.organization.is_some() || self.tenant.is_some(),
            "provide --organization and/or --tenant for the inventory scope"
        );
        let mut seeds = Vec::new();
        if self.organization.is_some() {
            seeds.push(AzureDevOpsOrganizationUrl::SHAPE);
            if self.auth_source != AuthSource::None {
                seeds.push(AzureDevOpsAuthSelection::SHAPE);
            }
        }
        if self.tenant.is_some()
            && !matches!(
                self.auth_source,
                AuthSource::None | AuthSource::PersonalAccessToken
            )
        {
            seeds.push(AzureBearerAuthenticationSelection::SHAPE);
        }
        let planner = DumpPlanner::new(known_functions(), known_things(), seeds);
        let plan = planner.plan(&self.target, cancellation)?;
        let mut report = DumpPlanReport {
            organization: self.organization.clone(),
            tenant: self.tenant,
            auth_source: self.auth_source,
            plan,
            diagram: self.diagram.clone(),
        };
        report.explain_assumptions();
        Ok((planner, report, self.target.clone()))
    }

    fn invoke_noninteractive(self, cancellation: &CancellationScope) -> Result<DumpPlanReport> {
        let (_, report, _) = self.build_plan(cancellation)?;
        if let Some(path) = &report.diagram {
            cancellation.bail_if_cancelled()?;
            let scene = ExcalidrawScene::from_discovery_plan(&report.plan)?;
            let json = scene.to_json()?;
            // Publish a complete file; cancellation before this short completion
            // unit leaves an existing destination intact.
            cancellation.with_deferral("writing the request plan diagram", |_| {
                let directory = path
                    .parent()
                    .filter(|path| !path.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
                let mut temporary = tempfile::NamedTempFile::new_in(directory)
                    .wrap_err_with(|| format!("Creating diagram beside {}", path.display()))?;
                temporary.write_all(json.as_bytes())?;
                temporary.flush()?;
                temporary
                    .persist(path)
                    .map_err(|error| error.error)
                    .wrap_err_with(|| format!("Publishing diagram {}", path.display()))?;
                eyre::Ok(())
            })?;
        }
        Ok(report)
    }
}

impl Operation for DumpPlanArgs {
    type Subspace = DumpPlanSubspace;
    type Output = DumpPlanReport;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        if self.diagram.is_some() {
            DumpPlanSubspace::WriteDiagram
        } else {
            DumpPlanSubspace::PlanOnly
        }
    }

    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec {
        match subspace {
            DumpPlanSubspace::PlanOnly => ActionSubspaceSpec::leaf(&[Effect::Read]),
            DumpPlanSubspace::WriteDiagram => {
                ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
            }
        }
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            ensure!(
                !self.interactive,
                "interactive planning requires a live terminal session"
            );
            self.invoke_noninteractive(executor.cancellation())
        })
    }
}

cloud_terrastodon_registry::register_operation!(
    DumpPlanArgs,
    cli {
        ask_by_default: true,
    },
);

cloud_terrastodon_app::register_cli_text_formatter!(
    DumpPlanArgs,
    DumpPlanReport,
    write_dump_plan
);
