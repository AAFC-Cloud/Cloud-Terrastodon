use crate::WindowAction;
use crate::WindowEvent;
use crate::WindowReply;
use crate::WindowRequest;
use cloud_terrastodon_ctmp_vox as rpc;
use cloud_terrastodon_pathing::AppDir;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

fn directory() -> PathBuf {
    AppDir::Temp.join("windows-v1")
}

fn address(path: &Path) -> Result<String> {
    #[cfg(windows)]
    {
        Ok(rpc::path_to_pipe_name(path))
    }
    #[cfg(not(windows))]
    {
        Ok(path
            .with_extension("sock")
            .to_str()
            .ok_or_else(|| eyre!("Invalid socket path"))?
            .to_owned())
    }
}

/// The rendezvous file belongs to this GUI process, is published only
/// after binding, and is removed when the listener task exits.
pub async fn serve_window(
    queue: mpsc::Sender<WindowRequest>,
    repaint: Arc<dyn Fn() + Send + Sync>,
) -> Result<()> {
    serve(directory(), queue, repaint).await
}

async fn serve(
    dir: PathBuf,
    queue: mpsc::Sender<WindowRequest>,
    repaint: Arc<dyn Fn() + Send + Sync>,
) -> Result<()> {
    std::fs::create_dir_all(&dir)?;
    let secret = uuid::Uuid::new_v4().to_string();
    let mut marker = tempfile::NamedTempFile::new_in(&dir)?;
    marker.write_all(secret.as_bytes())?;
    let path = dir.join(format!(
        "{}-{}.window",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    let listener = rpc::LocalLinkAcceptor::bind(address(&path)?)?;
    marker
        .into_temp_path()
        .persist_noclobber(&path)
        .map_err(|e| e.error)?;
    let _lifetime = tempfile::TempPath::try_from_path(path.clone())?;
    #[cfg(unix)]
    let _socket = tempfile::TempPath::try_from_path(path.with_extension("sock"))?;
    let service = rpc::WindowService {
        secret,
        queue,
        repaint,
    };
    let limit = Arc::new(tokio::sync::Semaphore::new(8));
    loop {
        let link = tokio::select! {
            _ = service.queue.closed() => return Ok(()),
            link = listener.accept() => link?,
        };
        let Ok(slot) = limit.clone().try_acquire_owned() else {
            continue;
        };
        let service = service.clone();
        tokio::spawn(async move {
            let _slot = slot;
            let _ = tokio::time::timeout(Duration::from_secs(20), async move {
                if let Ok(connection) = rpc::acceptor_on(link)
                    .on_lane(rpc::WindowControlDispatcher::new(service))
                    .establish_connection()
                    .await
                {
                    connection.closed().await;
                }
            })
            .await;
        });
    }
}

async fn connect(path: &Path) -> Result<(rpc::WindowControlClient, String)> {
    let secret = std::fs::read_to_string(path)?;
    uuid::Uuid::parse_str(&secret)?;
    let link = rpc::LocalLink::connect(&address(path)?).await?;
    let client = rpc::initiator_on(link)
        .establish::<rpc::WindowControlClient>()
        .await
        .map_err(|e| eyre!("Window connection failed: {e:?}"))?;
    Ok((client, secret))
}

async fn dispatch(dir: PathBuf, pid: Option<u32>, action: WindowAction) -> Result<WindowReply> {
    let mut windows = Vec::new();
    if dir.is_dir() {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            if path.extension().is_none_or(|ext| ext != "window") {
                continue;
            }
            let Some(id) = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.split_once('-'))
                .and_then(|(n, _)| n.parse::<u32>().ok())
            else {
                continue;
            };
            if pid.is_some_and(|p| p != id) {
                continue;
            }
            // Ignore stale discovery files after crashes. Never retry an action.
            let probe = async {
                let (client, secret) = connect(&path).await?;
                ensure!(
                    matches!(client.request(secret.clone(), WindowAction::Ping).await, Ok(WindowReply::Text(s)) if s == id.to_string()),
                    "Window did not identify itself"
                );
                eyre::Ok((id, client, secret))
            };
            if let Ok(Ok(window)) = tokio::time::timeout(Duration::from_secs(2), probe).await {
                windows.push(window);
            }
        }
    }
    if matches!(action, WindowAction::Ping) {
        return Ok(WindowReply::Text(
            windows
                .iter()
                .map(|(id, _, _)| id.to_string())
                .collect::<Vec<_>>()
                .join("\n"),
        ));
    }
    ensure!(
        windows.len() <= 1,
        "Multiple windows are open. Choose --pid from agent window list"
    );
    let (_, client, secret) = windows
        .pop()
        .ok_or_else(|| eyre!("No matching window. Start this build with ct egui"))?;
    client
        .request(secret, action)
        .await
        .map_err(|e| eyre!("Window RPC failed: {e:?}"))
}

pub(crate) async fn request(
    pid: Option<u32>,
    action: WindowAction,
    output: Option<PathBuf>,
) -> Result<String> {
    let response =
        tokio::time::timeout(Duration::from_secs(16), dispatch(directory(), pid, action))
            .await
            .wrap_err("Window request timed out")??;
    match response {
        WindowReply::Text(text) => Ok(text),
        WindowReply::Error(error) => {
            bail!("{error}");
        }
        WindowReply::Png(bytes) => {
            let path = output.ok_or_else(|| eyre!("Unexpected image response"))?;
            std::fs::File::create_new(&path)?.write_all(&bytes)?;
            Ok(path.display().to_string())
        }
        WindowReply::Events(_) => {
            bail!("Unexpected event response");
        }
    }
}

pub(crate) async fn request_events(pid: Option<u32>, after: u64) -> Result<Vec<WindowEvent>> {
    let response = tokio::time::timeout(
        Duration::from_secs(16),
        dispatch(directory(), pid, WindowAction::Events { after }),
    )
    .await
    .wrap_err("Window request timed out")??;
    match response {
        WindowReply::Events(events) => Ok(events),
        WindowReply::Error(error) => {
            bail!("{error}");
        }
        WindowReply::Text(_) | WindowReply::Png(_) => {
            bail!("Unexpected window response");
        }
    }
}

pub(crate) fn region(arg: &str) -> Result<[u32; 4]> {
    let bounds: [u32; 4] = arg
        .split(',')
        .map(|v| v.trim().parse())
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| eyre!("Expected x,y,width,height"))?;
    ensure!(bounds[2] > 0 && bounds[3] > 0, "Empty capture region");
    Ok(bounds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn local_window_rpc_authenticates_and_routes_one_request() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().to_owned();
        let (queue, mut requests) = mpsc::channel(1);
        let server = tokio::spawn(serve(root.clone(), queue, Arc::new(|| {})));
        let test = async {
            let marker = loop {
                if server.is_finished() {
                    bail!("listener stopped before publication");
                }
                if let Some(path) = std::fs::read_dir(&root)?
                    .filter_map(|e| e.ok().map(|entry| entry.path()))
                    .find(|p| p.extension().is_some_and(|e| e == "window"))
                {
                    break path;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            };
            let (client, _) = connect(&marker).await?;
            let denied = client
                .request("wrong".to_owned(), WindowAction::Chats)
                .await
                .map_err(|e| eyre!("RPC: {e:?}"))?;
            assert!(matches!(denied, WindowReply::Error(_)));
            assert!(requests.try_recv().is_err());
            let fetch = tokio::spawn(dispatch(
                root,
                Some(std::process::id()),
                WindowAction::Chats,
            ));
            let (action, reply) = requests
                .recv()
                .await
                .ok_or_else(|| eyre!("listener stopped"))?;
            assert!(matches!(action, WindowAction::Chats));
            reply
                .send(WindowReply::Text("chat".into()))
                .map_err(|_| eyre!("request dropped"))?;
            assert!(matches!(fetch.await??, WindowReply::Text(s) if s == "chat"));
            drop(requests);
            server.await??;
            assert!(!marker.exists());
            eyre::Ok(())
        };
        tokio::time::timeout(Duration::from_secs(10), test).await??;
        Ok(())
    }
}
