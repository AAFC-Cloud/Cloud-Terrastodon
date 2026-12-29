use crate::ollama_connection_refused;
use arbitrary::Arbitrary;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_ollama_types::OllamaServerVersionResponse;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use cloud_terrastodon_rest::RestService;
use eyre::Report;
use eyre::Result;
use eyre::WrapErr;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use http::Method;
use std::process::Stdio;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::process::Child;
use tokio::process::Command;
use tokio::sync::Mutex;
use tokio::time::sleep;
use tokio::time::timeout;

/// Starts an installed Ollama daemon on its default loopback address or reports
/// the version of the daemon already listening there. Readiness is checked with
/// [GET /api/version](https://docs.ollama.com/api-reference/get-version).
///
/// Uses the [Windows app](https://docs.ollama.com/windows) when found, and
/// otherwise launches a detached [`ollama serve`](https://docs.ollama.com/linux).
/// The server outlives the startup request and Cloud Terrastodon.
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(traits(Clone))]
pub struct OllamaServerStartRequest;

impl OllamaServerStartRequest {
    // A cold daemon can accept TCP connections more than 30 seconds before
    // it answers /api/version, including when the desktop app started it.
    const START_TIMEOUT: Duration = Duration::from_secs(90);

    async fn probe(
        server: &OllamaServerUrl,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<OllamaServerVersionResponse> {
        // Windows loopback TCP connect retransmits for about 2.1 seconds before
        // reporting WSAECONNREFUSED, so a shorter deadline would mask a closed
        // listener as a timeout.
        const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
        // Avoid creating REST artifacts for each retry while the process has
        // yet to listen. An open socket still needs the typed version check.
        let listener = tokio::select! {
            biased;
            () = executor.cancellation().cancelled() => {
                executor.cancellation().bail_if_cancelled()?;
                return Err(eyre!("Ollama probe cancelled"));
            }
            listener = timeout(
                CONNECT_TIMEOUT,
                TcpStream::connect(server.as_url().authority()),
            ) => listener.wrap_err("Waiting for the local Ollama listener")??,
        };
        drop(listener);
        executor.cancellation().bail_if_cancelled()?;
        RestRequest::from_method_and_url_for_service(
            Method::GET,
            server.as_url().join("api/version")?,
            RestService::Ollama,
        )?
        .transport_timeout(Self::START_TIMEOUT)
        .receive(executor)
        .await
    }

    fn spawn_server(server: &OllamaServerUrl) -> std::io::Result<Child> {
        #[cfg(windows)]
        let mut command = Self::windows_command();
        #[cfg(not(windows))]
        let mut command = {
            let mut command = Command::new("ollama");
            command.arg("serve");
            command
        };

        // Use the default listener for the standalone server. The desktop app
        // also reads settings from its own configuration.
        command
            .env("OLLAMA_HOST", server.as_url().authority())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            // https://learn.microsoft.com/windows/win32/procthread/process-creation-flags
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            command.creation_flags(DETACHED_PROCESS);
        }
        #[cfg(unix)]
        command.process_group(0);

        // Dropping the handle leaves the server running.
        command.spawn()
    }

    #[cfg(windows)]
    fn windows_command() -> Command {
        use std::env;
        use std::path::PathBuf;

        const APP_NAME: &str = "ollama app.exe";
        let local_app_data = env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let path = env::var_os("PATH");
        let directories: Vec<_> = path
            .as_ref()
            .into_iter()
            .flat_map(env::split_paths)
            .chain(local_app_data.iter().flat_map(|directory| {
                [
                    directory.join("Programs").join("Ollama"),
                    directory.join("Ollama"),
                ]
            }))
            .filter(|directory| directory.is_absolute())
            .collect();
        if let Some(app) = directories
            .iter()
            .map(|directory| directory.join(APP_NAME))
            .find(|path| path.is_file())
        {
            // Match the flags used by Ollama's Windows CLI autostart.
            // https://github.com/ollama/ollama/blob/main/cmd/start_windows.go
            let mut command = Command::new(app);
            command.args(["--hide", "--fast-startup"]);
            return command;
        }
        let cli = directories
            .iter()
            .map(|directory| directory.join("ollama.exe"))
            .find(|path| path.is_file())
            .unwrap_or_else(|| PathBuf::from("ollama.exe"));
        let mut command = Command::new(cli);
        command.arg("serve");
        command
    }
}

impl Operation for OllamaServerStartRequest {
    type Subspace = SingleActionSubspace;
    type Error = Report;
    type Output = OllamaServerVersionResponse;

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
        ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
    }

    fn invoke<'exec>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'exec, Self::Output>
    where
        Self: 'exec,
        Self::Output: 'exec,
    {
        Box::pin(async move {
            static STARTING: Mutex<()> = Mutex::const_new(());
            const PROBE_DELAY: Duration = Duration::from_millis(350);

            let _starting = STARTING.lock().await;
            let server = OllamaServerUrl::local()?;
            let refusal = match Self::probe(&server, &executor).await {
                Ok(version) => return Ok(version),
                Err(report) if ollama_connection_refused(&report) => report,
                Err(report) => return Err(report.wrap_err(format!("Checking Ollama at {server}"))),
            };
            executor.cancellation().bail_if_cancelled()?;
            let mut process = Self::spawn_server(&server).wrap_err(
                "Starting Ollama. Check that Ollama is installed and available on PATH",
            )?;

            let ready = timeout(Self::START_TIMEOUT, async {
                loop {
                    tokio::select! {
                        biased;
                        () = executor.cancellation().cancelled() => {
                            executor.cancellation().bail_if_cancelled()?;
                        }
                        () = sleep(PROBE_DELAY) => {}
                    }
                    executor.cancellation().bail_if_cancelled()?;
                    match Self::probe(&server, &executor).await {
                        Ok(version) => return Ok(version),
                        Err(report) if ollama_connection_refused(&report) => {}
                        Err(report) => {
                            return Err(report.wrap_err(format!("Checking Ollama at {server}")));
                        }
                    }
                }
            })
            .await;
            match ready {
                Ok(result) => result,
                Err(_) => {
                    let status = process.try_wait().wrap_err("Checking the Ollama process")?;
                    let detail = status.map_or_else(String::new, |status| {
                        format!(" Launcher exited with {status}.")
                    });
                    Err(refusal.wrap_err(format!(
                        "Ollama did not become ready at {server} in {} seconds.{detail} \
                         Check the Ollama logs or try running `ollama serve` in a terminal.",
                        Self::START_TIMEOUT.as_secs()
                    )))
                }
            }
        })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaServerStartRequest);
cloud_terrastodon_registry::register_arbitrary!(OllamaServerStartRequest);
cloud_terrastodon_registry::register_operation!(OllamaServerStartRequest);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;
    use tokio::io::AsyncReadExt;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn probe_reports_an_unbound_loopback_port_as_connection_refused() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        drop(listener);
        let server: OllamaServerUrl = format!("http://{address}").parse()?;
        CancellationToken::new()
            .with_async_scope(|scope| async move {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let error = OllamaServerStartRequest::probe(&server, &executor)
                    .await
                    .expect_err("an unbound loopback port should refuse the probe");
                assert!(ollama_connection_refused(&error), "{error:?}");
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn probe_reads_the_version_from_a_loopback_listener() -> Result<()> {
        check_version_after(Duration::ZERO).await
    }

    #[tokio::test]
    #[ignore = "simulates a slow cold start with a real loopback HTTP connection"]
    async fn probe_waits_for_a_cold_daemon_after_the_port_opens() -> Result<()> {
        check_version_after(Duration::from_secs(35)).await
    }

    async fn check_version_after(delay: Duration) -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let server: OllamaServerUrl = format!("http://{address}").parse()?;
        let mock = tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await?;
                let mut request = Vec::new();
                let mut buffer = [0u8; 512];
                loop {
                    let read = stream.read(&mut buffer).await?;
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..read]);
                    if request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                // The listener probe opens and drops a connection before the
                // typed version request, so wait for the HTTP request itself.
                if request.is_empty() {
                    continue;
                }
                let request = String::from_utf8_lossy(&request);
                assert!(
                    request.starts_with("GET /api/version HTTP/1.1\r\n"),
                    "{request}"
                );
                sleep(delay).await;
                let body = r#"{"version":"0.12.0"}"#;
                stream
                    .write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                        .as_bytes(),
                    )
                    .await?;
                stream.shutdown().await?;
                break;
            }
            Ok::<(), std::io::Error>(())
        });
        let version = CancellationToken::new()
            .with_async_scope(|scope| async move {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                OllamaServerStartRequest::probe(&server, &executor).await
            })
            .await?;
        mock.await??;
        assert_eq!(version.version, "0.12.0");
        eyre::Ok(())
    }
}
