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

#[cfg(windows)]
fn protect_marker(file: &std::fs::File) -> Result<()> {
    use std::mem::size_of_val;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Security::ACL_REVISION;
    use windows::Win32::Security::AddAccessAllowedAce;
    use windows::Win32::Security::Authorization::SE_FILE_OBJECT;
    use windows::Win32::Security::Authorization::SetSecurityInfo;
    use windows::Win32::Security::DACL_SECURITY_INFORMATION;
    use windows::Win32::Security::GetTokenInformation;
    use windows::Win32::Security::InitializeAcl;
    use windows::Win32::Security::PROTECTED_DACL_SECURITY_INFORMATION;
    use windows::Win32::Security::TOKEN_QUERY;
    use windows::Win32::Security::TOKEN_USER;
    use windows::Win32::Security::TokenUser;
    use windows::Win32::System::Threading::GetCurrentProcess;
    use windows::Win32::System::Threading::OpenProcessToken;
    use windows::core::Owned;

    // Both aligned buffers fit a maximum-size SID (68 bytes), its header
    // and alignment, even with 32-bit pointers.
    let mut user = [0usize; 32];
    let mut acl = [0u32; 32];
    let mut needed = 0;
    let dacl = acl.as_mut_ptr().cast();
    let mut token = HANDLE::default();
    // SAFETY: the token remains open during the query. The SID in user is
    // copied into acl before either buffer goes away. SetSecurityInfo borrows
    // the exclusively opened marker handle and the initialized DACL.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let token: Owned<HANDLE> = Owned::new(token);
        GetTokenInformation(
            *token,
            TokenUser,
            Some(user.as_mut_ptr().cast()),
            size_of_val(&user) as u32,
            &mut needed,
        )?;
        let sid = (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        InitializeAcl(dacl, size_of_val(&acl) as u32, ACL_REVISION)?;
        // Grant the current user FILE_ALL_ACCESS, with no inherited entries.
        AddAccessAllowedAce(dacl, ACL_REVISION, 0x001f01ff, sid)?;
        SetSecurityInfo(
            HANDLE(file.as_raw_handle()),
            SE_FILE_OBJECT,
            PROTECTED_DACL_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(dacl),
            None,
        )
        .ok()
        .wrap_err("Installing the window marker ACL")?;
    }
    Ok(())
}

#[cfg(windows)]
fn dead_pid(pid: u32) -> bool {
    use windows::Win32::Foundation::ERROR_INVALID_PARAMETER;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Foundation::WAIT_FAILED;
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::System::Threading::OpenProcess;
    use windows::Win32::System::Threading::PROCESS_SYNCHRONIZE;
    use windows::Win32::System::Threading::WaitForSingleObject;
    use windows::core::Error;
    use windows::core::Owned;

    // SAFETY: OpenProcess transfers ownership on success. The nonblocking
    // wait borrows that process handle for the duration of the call.
    unsafe {
        let process: Owned<HANDLE> = match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(handle) => Owned::new(handle),
            Err(error) if error.code() == ERROR_INVALID_PARAMETER.to_hresult() => return true,
            Err(error) => {
                tracing::warn!(pid, %error, "Could not check window process");
                return false;
            }
        };
        let status = WaitForSingleObject(*process, 0);
        if status == WAIT_FAILED {
            let error = Error::from_thread();
            tracing::warn!(pid, %error, "Could not check window process status");
        }
        status == WAIT_OBJECT_0
    }
}

#[cfg(unix)]
fn dead_pid(pid: u32) -> bool {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    let Ok(pid) = i32::try_from(pid) else {
        return true;
    };
    // SAFETY: signal zero probes existence without sending a signal. ESRCH is 3.
    pid > 0
        && unsafe { kill(pid, 0) } == -1
        && std::io::Error::last_os_error().raw_os_error() == Some(3)
}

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
    let temporary = dir.join(uuid::Uuid::new_v4().to_string());
    let mut options = std::fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Exclude other handles until the protected DACL is installed.
        options.share_mode(0).access_mode(0x40000000 | 0x00040000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut marker = options.open(&temporary)?;
    let pending = tempfile::TempPath::try_from_path(temporary)?;
    #[cfg(windows)]
    protect_marker(&marker)?;
    marker.write_all(secret.as_bytes())?;
    drop(marker);
    let path = dir.join(format!(
        "{}-{}.window",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    let listener = rpc::LocalLinkAcceptor::bind(address(&path)?)?;
    pending.persist_noclobber(&path).map_err(|e| e.error)?;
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
            let serve = async move {
                let connection = rpc::acceptor_on(link)
                    .on_lane(rpc::WindowControlDispatcher::new(service))
                    .establish_connection()
                    .await
                    .wrap_err("Establishing window connection")?;
                connection.closed().await;
                eyre::Ok(())
            };
            match tokio::time::timeout(Duration::from_secs(20), serve).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    tracing::warn!(error = %format_args!("{error:#}"), "Window connection failed")
                }
                Err(error) => tracing::warn!(%error, "Window connection timed out"),
            }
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
        .wrap_err("Window connection failed")?;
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
            if dead_pid(id) {
                if let Err(error) = std::fs::remove_file(&path)
                    && error.kind() != std::io::ErrorKind::NotFound
                {
                    tracing::warn!(%error, marker = %path.display(), "Failed to remove stale window marker");
                }
                continue;
            }
            if pid.is_some_and(|p| p != id) {
                continue;
            }
            // Ignore stale discovery files after crashes. Never retry an action.
            let probe = async {
                let (client, secret) = connect(&path).await?;
                let reply = client
                    .request(secret.clone(), WindowAction::Ping)
                    .await
                    .wrap_err("Window probe failed")?;
                ensure!(
                    matches!(reply, WindowReply::Text(s) if s == id.to_string()),
                    "Window did not identify itself"
                );
                eyre::Ok((id, client, secret))
            };
            match tokio::time::timeout(Duration::from_secs(2), probe).await {
                Ok(Ok(window)) => windows.push(window),
                Ok(Err(error)) => {
                    tracing::warn!(id, error = %format_args!("{error:#}"), "Window probe failed")
                }
                Err(error) => tracing::warn!(id, %error, "Window probe timed out"),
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
        .wrap_err("Window RPC failed")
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
        .map_err(|values: Vec<u32>| {
            eyre!("Expected x,y,width,height, got {} values", values.len())
        })?;
    ensure!(bounds[2] > 0 && bounds[3] > 0, "Empty capture region");
    Ok(bounds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn discovery_unlinks_dead_process_markers() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let stale = dir.path().join("4294967295-stale.window");
        std::fs::write(&stale, "stale")?;
        dispatch(dir.path().into(), None, WindowAction::Ping).await?;
        assert!(!stale.exists());
        assert!(!dead_pid(std::process::id()));
        Ok(())
    }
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
                .wrap_err("Window RPC failed")?;
            assert!(matches!(denied, WindowReply::Error(_)));
            assert!(requests.try_recv().is_err());
            let fetch = tokio::spawn(dispatch(
                root,
                Some(std::process::id()),
                WindowAction::Chats,
            ));
            let (ping, respond) = requests
                .recv()
                .await
                .ok_or_else(|| eyre!("missing frame probe"))?;
            assert!(matches!(ping, WindowAction::Ping));
            assert!(!fetch.is_finished());
            respond
                .send(WindowReply::Text(std::process::id().to_string()))
                .expect("probe abandoned");
            let (action, reply) = requests
                .recv()
                .await
                .ok_or_else(|| eyre!("listener stopped"))?;
            assert!(matches!(action, WindowAction::Chats));
            reply
                .send(WindowReply::Text("chat".into()))
                .expect("request dropped");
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
