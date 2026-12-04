use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
use cloud_terrastodon_shell::ShellVariables;
use eyre::Result;
use facet::Facet;

/// Read and transform data or assign variables in a temporary shell workspace.
#[derive(Debug, Facet)]
pub struct ShellArgs {
    /// Pass the expression as one quoted argument.
    #[facet(figue::positional)]
    pub expression: String,
}

impl ShellArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.expression
            .parse::<CloudTerrastodonShellExpression>()?
            .prepare_notebook(executor)
            .await?
            .invoke_with_variables_mut(executor, &mut ShellVariables::default())
            .await
    }
}
