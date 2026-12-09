use crate::AzureDevOpsRestSubspace;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_cli_types::HttpMethodCli;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_rest::RestRequest;
use cloud_terrastodon_rest::RestResponseBody;
use cloud_terrastodon_rest::SerializableRestResponse;
use cloud_terrastodon_rest::read_optional_body;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::io::Write;

// TODO: deprecate in favour of top-level rest command
/// Arguments for issuing raw Azure DevOps REST calls.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsRestArgs {
    /// Organization scope for account selection.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,

    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,

    /// The HTTP method to use for the REST call.
    #[facet(figue::named)]
    pub method: HttpMethodCli,

    /// The Azure DevOps REST API URL to call (e.g., https://dev.azure.com/{organization}/_apis/projects).
    #[facet(figue::named)]
    pub url: String,

    /// Optional request body for POST/PUT requests. If begins with '@', reads from file.
    #[facet(figue::named)]
    pub body: Option<String>,
}

impl Operation for AzureDevOpsRestArgs {
    type Subspace = AzureDevOpsRestSubspace;
    type Output = SerializableRestResponse;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        if matches!(
            self.method.0.as_str(),
            "GET" | "HEAD" | "OPTIONS"
        ) {
            AzureDevOpsRestSubspace::ReadOnly
        } else {
            AzureDevOpsRestSubspace::Mutate
        }
    }

    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec {
        match subspace {
            AzureDevOpsRestSubspace::ReadOnly => ActionSubspaceSpec::leaf(&[Effect::Read]),
            AzureDevOpsRestSubspace::Mutate => {
                ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
            }
        }
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let auth_selection = self.authentication.resolve(&self.organization, &executor).await?;
            let mut request =
                RestRequest::new(self.method.0, &self.url)?.authentication(auth_selection.into());
            request.body = read_optional_body(self.body).await?;
            request.receive_raw(&executor).await
        })
    }
}

impl AzureDevOpsRestArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let response = self.execute(executor).await?;
        let result = response.error_for_status().map_err(Into::into);
        Ok(CliOutput::facet_with_text(response, write_response_body).with_result(result))
    }
}

fn write_response_body(
    response: &SerializableRestResponse,
    writer: &mut dyn Write,
    _scope: &CancellationScope,
) -> Result<()> {
    let body = match &response.body {
        RestResponseBody::Json(body) => body.as_str(),
        RestResponseBody::Text(body) => body.as_str(),
    };
    writer.write_all(body.as_bytes())?;
    Ok(())
}

async fn prepare_azure_devops_rest(
    args: &mut AzureDevOpsRestArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsRestArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsRestArgs,
    cli {
        ask_by_default: true,
    },
);

cloud_terrastodon_app::register_cli_prepare!(AzureDevOpsRestArgs, prepare_azure_devops_rest);

cloud_terrastodon_app::register_cli_text_formatter!(
    AzureDevOpsRestArgs,
    SerializableRestResponse,
    write_response_body
);
