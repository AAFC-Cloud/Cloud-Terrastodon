#![cfg(test)]

use cloud_terrastodon_auth_types::AuthenticationSelection;
use cloud_terrastodon_auth_types::Authorization;
use cloud_terrastodon_auth_types::AzureBearerAuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_cache::ArtifactFailure;
use cloud_terrastodon_cache::ArtifactFilePath;
use cloud_terrastodon_cache::ArtifactObservation;
use cloud_terrastodon_cache::ArtifactRetention;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::CacheScope;
use cloud_terrastodon_cache::ExecutorKind;
use cloud_terrastodon_cache::NonEmptyString;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_cache::WorkOutput;
use cloud_terrastodon_cache::WorkReuse;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::TestAuthenticationProvider;
use cloud_terrastodon_rest::RequestHeaders;
use cloud_terrastodon_rest::RestHttpError;
use cloud_terrastodon_rest::RestRequest;
use cloud_terrastodon_rest::RestService;
use eyre::Result;
use facet::Facet;
use http::Method;
use std::cell::Cell;
use std::future::Future;
use std::future::poll_fn;
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::task::Poll;
use std::time::Duration;
use teamy_cancellation::CancellationError;
use teamy_cancellation::CancellationToken;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tracing::Instrument;
use tracing::Level;
use tracing::info_span;

struct Operation;
struct Wrapper;
static DECODES: AtomicUsize = AtomicUsize::new(0);
static CONVERSIONS: AtomicUsize = AtomicUsize::new(0);

// Neither Clone nor Facet: this is a domain conversion, not a second JSON decode.
#[derive(Debug)]
struct ConvertedNumber(u64);
impl TryFrom<u64> for ConvertedNumber {
    type Error = eyre::Report;
    fn try_from(value: u64) -> Result<Self> {
        CONVERSIONS.fetch_add(1, Ordering::SeqCst);
        eyre::ensure!(
            value != 0,
            "synthetic zero is rejected by the domain conversion"
        );
        Ok(Self(value))
    }
}
impl TryFrom<i64> for ConvertedNumber {
    type Error = eyre::Report;
    fn try_from(value: i64) -> Result<Self> {
        Ok(Self(value.try_into()?))
    }
}

#[derive(Facet)]
#[facet(proxy = u64)]
struct CountedNumber(u64);
impl TryFrom<u64> for CountedNumber {
    type Error = eyre::Report;
    fn try_from(value: u64) -> Result<Self> {
        DECODES.fetch_add(1, Ordering::SeqCst);
        Ok(Self(value))
    }
}
impl From<&CountedNumber> for u64 {
    fn from(value: &CountedNumber) -> Self {
        value.0
    }
}

/// A local TCP peer exercising the actual transport, never a production endpoint.
struct LocalServer {
    url: reqwest::Url,
    requests: Arc<AtomicUsize>,
    content_types: Arc<Mutex<Vec<Vec<String>>>>,
    observed: Arc<Notify>,
    task: tokio::task::JoinHandle<()>,
}
impl LocalServer {
    async fn start(status: u16, body: &'static str, gate: Option<Arc<Notify>>) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let url = reqwest::Url::parse(&format!("http://{}/synthetic", listener.local_addr()?))?;
        let requests = Arc::new(AtomicUsize::new(0));
        let content_types = Arc::new(Mutex::new(Vec::new()));
        let observed = Arc::new(Notify::new());
        let request_count = Arc::clone(&requests);
        let request_content_types = Arc::clone(&content_types);
        let observed_request = Arc::clone(&observed);
        let task = tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let header_end = loop {
                    let mut bytes = [0; 4096];
                    let count = stream.read(&mut bytes).await.unwrap();
                    assert_ne!(count, 0);
                    request.extend_from_slice(&bytes[..count]);
                    if let Some(index) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                        break index + 4;
                    }
                };
                let headers = String::from_utf8_lossy(&request[..header_end]);
                let length = headers
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or_default();
                let content_types = headers
                    .lines()
                    .filter_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-type")
                            .then(|| value.trim().to_owned())
                    })
                    .collect();
                while request.len() < header_end + length {
                    let mut bytes = [0; 4096];
                    let count = stream.read(&mut bytes).await.unwrap();
                    assert_ne!(count, 0);
                    request.extend_from_slice(&bytes[..count]);
                }
                request_content_types.lock().unwrap().push(content_types);
                request_count.fetch_add(1, Ordering::SeqCst);
                observed_request.notify_one();
                if let Some(gate) = &gate {
                    gate.notified().await;
                }
                let response = format!(
                    "HTTP/1.1 {status} Synthetic\r\nContent-Type: application/json\r\nx-ms-continuationtoken: synthetic-next\r\nRetry-After: 1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                // A cancelled read may deliberately close before the response arrives.
                let _ = stream.write_all(response.as_bytes()).await;
            }
        });
        Ok(Self {
            url,
            requests,
            content_types,
            observed,
            task,
        })
    }
    fn request(&self, method: Method) -> Result<RestRequest> {
        Ok(RestRequest::from_method_and_url_for_service(
            method,
            self.url.clone(),
            RestService::MicrosoftGraph,
        )?
        .authentication(AuthenticationSelection::AzureBearer(
            AzureBearerAuthenticationSelection {
                account_id: "11111111-1111-1111-1111-111111111111"
                    .parse()
                    .expect("synthetic account ID"),
                auth_source: AzureBearerAuthSource::Browser,
                tenant_id: "11111111-1111-1111-1111-111111111111".parse()?,
            },
        ))
        .cache(key()))
    }
}

#[tokio::test]
async fn cold_rest_lookup_explains_the_disk_miss_before_sending() -> Result<()> {
    let log = tempfile::NamedTempFile::new()?;
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(Level::DEBUG)
        .with_ansi(false)
        .with_writer(log.reopen()?)
        .finish();
    // Use one process-wide subscriber so sibling tests cannot register cache
    // log callsites against an empty dispatcher. Select this request's span below.
    tracing::subscriber::set_global_default(subscriber)?;
    tracing::callsite::rebuild_interest_cache();
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            let server = LocalServer::start(200, "[7]", None).await?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(TestAuthenticationProvider::new(
                    "synthetic-test-session",
                    Authorization::bearer("synthetic-test-credential")?,
                )?),
                scope,
            );
            let owner = CacheOperationOwner::of::<Operation>();
            let request = server.request(Method::GET)?;
            request
                .clone()
                .receive_cached::<Vec<u64>>(&executor, owner)
                .await?;
            executor.cache()?.release_memory()?;
            request.receive_cached::<Vec<u64>>(&executor, owner).await?;

            assert_eq!(server.requests.load(Ordering::SeqCst), 1);
            eyre::Ok(())
        })
        .instrument(info_span!("cold_rest_cache_lookup"))
        .await?;

    let contents = std::fs::read_to_string(log.path())?;
    let log = contents
        .lines()
        .filter(|line| line.contains("cold_rest_cache_lookup:"))
        .collect::<Vec<_>>()
        .join("\n");
    let position = |message| {
        log.find(message)
            .unwrap_or_else(|| panic!("Missing {message} in the cache lookup log:\n{log}"))
    };
    let memory_miss = position("Memory cache miss: no decoded result");
    let disk_miss = position("Disk cache miss: no valid artifact selection");
    let sent = position("Executing REST request");
    let replayed = position("Replayed cached REST response");
    assert!(memory_miss < disk_miss && disk_miss < sent && sent < replayed);
    assert_eq!(log.matches("Disk cache miss:").count(), 1);
    Ok(())
}

#[tokio::test]
async fn cancellation_while_waiting_for_cache_ownership_does_not_send_http() -> Result<()> {
    for shared in [false, true] {
        let token = CancellationToken::new();
        let requester = token.clone();
        token
            .with_async_scope(|scope| async move {
                let directory = tempfile::tempdir()?;
                let owner = WorkCache::new(directory.path())?;
                owner.acquire(&scope).await?;
                let authentication = Arc::new(TestAuthenticationProvider::new(
                    "synthetic-test-session",
                    Authorization::bearer("synthetic-test-credential")?,
                )?);
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::new(directory.path())?,
                    authentication.clone(),
                    scope,
                );
                let server = LocalServer::start(200, "9", None).await?;
                let mut running = Box::pin(async {
                    if shared {
                        server
                            .request(Method::GET)?
                            .artifact_retention(ArtifactRetention::Disabled)
                            .receive_with_mapper_cached(
                                |value: Arc<u64>, _| Ok((value, ())),
                                &executor,
                                CacheOperationOwner::of::<Operation>(),
                            )
                            .await?;
                    } else {
                        server
                            .request(Method::POST)?
                            .receive_with_mapper(|value: u64, _| Ok((value, ())), &executor)
                            .await?;
                    }
                    eyre::Ok(())
                });
                poll_fn(|context| {
                    assert!(Future::poll(running.as_mut(), context).is_pending());
                    Poll::Ready(())
                })
                .await;
                requester.request_cancel("cancel before acquiring the REST cache root");
                let error = tokio::time::timeout(Duration::from_secs(10), running)
                    .await?
                    .unwrap_err();
                assert!(error.downcast_ref::<CancellationError>().is_some());
                assert_eq!(server.requests.load(Ordering::SeqCst), 0);
                assert_eq!(authentication.authorizations.load(Ordering::SeqCst), 0);
                assert!(files_named(directory.path(), "manifest.json")?.is_empty());
                // Cancellation must finish while the unrelated owner still
                // holds the root, without waiting for it to exit.
                drop(owner);
                eyre::Ok(())
            })
            .await?;
    }
    Ok(())
}

#[tokio::test]
async fn body_content_types_preserve_explicit_media_types_and_default_to_json() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            let server = LocalServer::start(200, "7", None).await?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(TestAuthenticationProvider::new(
                    "synthetic-test-session",
                    Authorization::bearer("synthetic-test-credential")?,
                )?),
                scope,
            );
            server
                .request(Method::PATCH)?
                .headers(RequestHeaders::from_header(
                    "Content-Type",
                    "application/json-patch+json",
                )?)
                .body("[]")
                .receive::<u64>(&executor)
                .await?;
            server
                .request(Method::POST)?
                .body("{}")
                .receive::<u64>(&executor)
                .await?;
            assert_eq!(
                *server.content_types.lock().unwrap(),
                [
                    vec!["application/json-patch+json".to_owned()],
                    vec!["application/json".to_owned()],
                ]
            );
            Ok(())
        })
        .await
}
impl Drop for LocalServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}
fn key() -> CacheKey {
    CacheKey {
        scope: CacheScope::try_from_components(["synthetic", "rest"]).unwrap(),
        valid_for: Duration::from_secs(3600),
    }
}
fn files_named(root: &Path, name: &str) -> Result<Vec<std::path::PathBuf>> {
    let mut pending = vec![root.to_path_buf()];
    let mut matches = Vec::new();
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(directory)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                pending.push(entry.path());
            } else if entry.file_name() == name {
                matches.push(entry.path());
            }
        }
    }
    Ok(matches)
}

#[tokio::test]
async fn canonical_conversion_shares_non_clone_values_and_rejects_another_wire_contract()
-> Result<()> {
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            let server = LocalServer::start(200, "7", None).await?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(TestAuthenticationProvider::new(
                    "synthetic-test-session",
                    Authorization::bearer("synthetic-test-credential")?,
                )?),
                scope,
            );
            let owner = CacheOperationOwner::of::<ConvertedNumber>();
            let before = CONVERSIONS.load(Ordering::SeqCst);
            let first = server
                .request(Method::GET)?
                .receive_converted_cached::<u64, ConvertedNumber>(&executor, owner)
                .await?;
            let again = server
                .request(Method::GET)?
                .receive_converted_cached::<u64, ConvertedNumber>(&executor, owner)
                .await?;
            assert!(Arc::ptr_eq(&first, &again));
            assert_eq!(first.0, 7);
            assert_eq!(CONVERSIONS.load(Ordering::SeqCst), before + 1);
            assert!(
                server
                    .request(Method::GET)?
                    .receive_converted_cached::<i64, ConvertedNumber>(&executor, owner)
                    .await
                    .is_err()
            );
            assert_eq!(server.requests.load(Ordering::SeqCst), 1);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn rejected_domain_conversion_retains_artifacts_without_publishing_a_result() -> Result<()> {
    // Separate conversion avoids sharing the successful test's instrumentation.
    #[derive(Debug)]
    struct Rejected;
    impl TryFrom<u64> for Rejected {
        type Error = std::io::Error;
        fn try_from(_: u64) -> std::result::Result<Self, Self::Error> {
            Err(std::io::Error::other("synthetic conversion rejection"))
        }
    }
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            let server = LocalServer::start(200, "0", None).await?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(TestAuthenticationProvider::new(
                    "synthetic-test-session",
                    Authorization::bearer("synthetic-test-credential")?,
                )?),
                scope,
            );
            for _ in 0..2 {
                let error = server
                    .request(Method::GET)?
                    .receive_converted_cached::<u64, Rejected>(
                        &executor,
                        CacheOperationOwner::of::<Rejected>(),
                    )
                    .await
                    .unwrap_err();
                let failure = error.downcast_ref::<ArtifactFailure>().unwrap();
                let payload = ArtifactFilePath::new("payload.bin")?;
                assert!(failure.preview(&payload, 4096)?.contains(&b'\n'));
                assert!(
                    failure
                        .files()?
                        .iter()
                        .any(|file| file.as_str().starts_with("diagnostics/"))
                );
                assert!(
                    !failure
                        .without_directory(&format!("{error:?}"))
                        .contains("artifacts-v2")
                );
                assert_eq!(
                    error.downcast_ref::<std::io::Error>().unwrap().to_string(),
                    "synthetic conversion rejection"
                );
            }
            assert_eq!(server.requests.load(Ordering::SeqCst), 2);
            assert_eq!(
                files_named(executor.cache()?.root(), "response.body.json")?.len(),
                2
            );
            assert!(files_named(executor.cache()?.root(), "selection.json")?.is_empty());
            Ok(())
        })
        .await
}

#[tokio::test]
async fn canonical_hits_share_decode_but_keep_metadata_and_every_callers_policy() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            let server = LocalServer::start(200, "7", None).await?;
            let authentication = Arc::new(TestAuthenticationProvider::new(
                "synthetic-test-session",
                Authorization::bearer("synthetic-test-credential")?,
            )?);
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                authentication.clone(),
                scope,
            );
            DECODES.store(0, Ordering::SeqCst);
            let request = server.request(Method::GET)?;
            let owner = CacheOperationOwner::of::<Operation>();
            let (first, joined) = executor
                .join2(
                    async |child| {
                        request
                            .clone()
                            .receive_cached::<CountedNumber>(&child, owner)
                            .await
                    },
                    async |child| {
                        request
                            .clone()
                            .receive_cached::<CountedNumber>(&child, owner)
                            .await
                    },
                )
                .await?;
            assert!(Arc::ptr_eq(&first, &joined));
            let calls = Cell::new(0);
            let label = String::from("borrowed policy output");
            let (mapped, borrowed) = request
                .clone()
                .receive_with_mapper_cached(
                    |value: Arc<CountedNumber>, response| {
                        calls.set(calls.get() + 1);
                        assert_eq!(
                            response.header("x-ms-continuationtoken"),
                            Some("synthetic-next")
                        );
                        Ok((value, label.as_str()))
                    },
                    &executor,
                    owner,
                )
                .await?;
            assert!(Arc::ptr_eq(&first, &mapped));
            assert!(std::ptr::eq(borrowed.as_ptr(), label.as_ptr()));
            let error = request
                .clone()
                .receive_with_validator_cached::<CountedNumber, _>(
                    |_| {
                        calls.set(calls.get() + 1);
                        eyre::bail!("synthetic caller rejection");
                    },
                    &executor,
                    owner,
                )
                .await
                .err()
                .unwrap();
            assert!(format!("{error:#}").contains("synthetic caller rejection"));
            let (retained, token) = request
                .clone()
                .receive_with_ms_continuation_token_cached::<CountedNumber>(&executor, owner)
                .await?;
            assert!(Arc::ptr_eq(&first, &retained));
            assert_eq!(token.as_deref(), Some("synthetic-next"));
            assert_eq!(calls.get(), 2);
            assert_eq!(DECODES.load(Ordering::SeqCst), 1);
            assert_eq!(server.requests.load(Ordering::SeqCst), 1);
            assert_eq!(authentication.authorizations.load(Ordering::SeqCst), 1);
            authentication
                .allow_authenticated
                .store(false, Ordering::SeqCst);
            assert!(
                request
                    .receive_cached::<CountedNumber>(&executor, owner)
                    .await
                    .is_err()
            );
            assert_eq!(server.requests.load(Ordering::SeqCst), 1);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn cancelling_the_transport_leader_releases_a_waiters_retry() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            let gate = Arc::new(Notify::new());
            let server = LocalServer::start(200, "11", Some(gate.clone())).await?;
            let authentication = Arc::new(TestAuthenticationProvider::new("synthetic-test-session", Authorization::bearer("synthetic-test-credential")?)?);
            let cache = WorkCache::temporary()?;
            let executor = CloudTerrastodonExecutor::new(cache.clone(), authentication.clone(), scope);
            let owner = CacheOperationOwner::of::<Operation>();
            let request = server.request(Method::GET)?;
            let leader_token = CancellationToken::new();
            let leader_request = request.clone();
            let leader = leader_token.cancellable_scope(|leader_scope| async {
                let leader_executor = CloudTerrastodonExecutor::new(cache, authentication.clone(), leader_scope);
                leader_request.receive_cached::<u64>(&leader_executor, owner).await
            });
            let mut leader = Box::pin(leader);
            tokio::time::timeout(Duration::from_secs(10), async {
                tokio::select! {
                    result = &mut leader => panic!("leader completed before the peer released its response: {result:?}"),
                    () = server.observed.notified() => (),
                }
            }).await?;

            let waiter = request.clone().receive_cached::<u64>(&executor, owner);
            tokio::pin!(waiter);
            std::future::poll_fn(|context| {
                assert!(std::future::Future::poll(waiter.as_mut(), context).is_pending());
                std::task::Poll::Ready(())
            }).await;
            assert_eq!(server.requests.load(Ordering::SeqCst), 1);
            leader_token.request_cancel("cancel only the read which reached the peer first");
            assert!(tokio::time::timeout(Duration::from_secs(10), &mut leader).await?.is_err());
            // The scope future owns its suspended child until dropped, as an awaited job would be.
            drop(leader);
            assert!(files_named(executor.cache()?.root(), "selection.json")?.is_empty());
            assert!(files_named(executor.cache()?.root(), "response.body.json")?.is_empty());

            // Release the abandoned response so this serial peer can accept the retry.
            gate.notify_one();
            tokio::time::timeout(Duration::from_secs(10), async {
                tokio::select! {
                    result = &mut waiter => panic!("waiter completed before its response was released: {result:?}"),
                    () = server.observed.notified() => (),
                }
            }).await?;
            assert_eq!(server.requests.load(Ordering::SeqCst), 2);
            gate.notify_one();
            let value = tokio::time::timeout(Duration::from_secs(10), &mut waiter).await??;
            assert_eq!(*value, 11);
            let warm = request.receive_cached::<u64>(&executor, owner).await?;
            assert!(Arc::ptr_eq(&value, &warm));
            assert_eq!(server.requests.load(Ordering::SeqCst), 2);
            assert_eq!(authentication.authorizations.load(Ordering::SeqCst), 2);
            assert_eq!(files_named(executor.cache()?.root(), "response.body.json")?.len(), 1);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn wrappers_and_rest_envelopes_share_a_scope_without_sharing_their_type_claim() -> Result<()>
{
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            let server = LocalServer::start(200, "[1,2,3]", None).await?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(TestAuthenticationProvider::new(
                    "synthetic-test-session",
                    Authorization::bearer("synthetic-test-credential")?,
                )?),
                scope,
            );
            let request = server.request(Method::GET)?;
            let wrapper = || {
                executor.cached_work(
                    ExecutorKind::InProcess,
                    key(),
                    CacheOperationOwner::of::<Wrapper>(),
                    &request.authentication,
                    NonEmptyString::new("wrapper")?,
                    WorkReuse::ReusableRead,
                    async |child| {
                        Ok(WorkOutput::new(
                            request
                                .clone()
                                .receive_cached::<Vec<u64>>(
                                    &child,
                                    CacheOperationOwner::of::<Operation>(),
                                )
                                .await?
                                .len(),
                            ArtifactObservation::now(),
                        ))
                    },
                )
            };
            assert_eq!(*wrapper()?.await?, 3);
            assert_eq!(*wrapper()?.await?, 3);
            assert_eq!(server.requests.load(Ordering::SeqCst), 1);
            executor
                .cache()?
                .invalidate(&key().scope, executor.cancellation())
                .await?;
            assert_eq!(*wrapper()?.await?, 3);
            assert_eq!(server.requests.load(Ordering::SeqCst), 2);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn owned_mutations_never_share_and_keep_their_outcome_after_cancellation() -> Result<()> {
    let token = CancellationToken::new();
    token
        .with_async_scope(|scope| async {
            let gate = Arc::new(Notify::new());
            let server = LocalServer::start(200, "9", Some(gate.clone())).await?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(TestAuthenticationProvider::new(
                    "synthetic-test-session",
                    Authorization::bearer("synthetic-test-credential")?,
                )?),
                scope,
            );
            let request = server.request(Method::POST)?.body("synthetic input");
            let future = request.clone().receive::<u64>(&executor);
            let control = async {
                server.observed.notified().await;
                token.request_cancel("cancel after mutation reached local peer");
                gate.notify_one();
            };
            let (value, ()) = tokio::join!(future, control);
            assert_eq!(value?, 9);
            assert_eq!(
                files_named(executor.cache()?.root(), "response.body.json")?.len(),
                1
            );
            assert!(files_named(executor.cache()?.root(), "selection.json")?.is_empty());
            eyre::Ok(())
        })
        .await?;
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            let server = LocalServer::start(200, "9", None).await?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(TestAuthenticationProvider::new(
                    "synthetic-test-session",
                    Authorization::bearer("synthetic-test-credential")?,
                )?),
                scope,
            );
            let request = server.request(Method::POST)?;
            let (first, second) = executor
                .join2(
                    async |child| request.clone().receive::<u64>(&child).await,
                    async |child| request.clone().receive::<u64>(&child).await,
                )
                .await?;
            assert_eq!((first, second), (9, 9));
            assert_eq!(server.requests.load(Ordering::SeqCst), 2);
            assert!(
                request
                    .receive_cached::<u64>(&executor, CacheOperationOwner::of::<Operation>())
                    .await
                    .is_err()
            );
            assert_eq!(server.requests.load(Ordering::SeqCst), 2);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn transport_timeout_retains_failure_artifacts_and_finishes_owed_cleanup() -> Result<()> {
    let token = CancellationToken::new();
    token
        .with_async_scope(|scope| async {
            // Keep the real HTTP peer silent after it has read the mutation.
            // Only the transport deadline, never a released response, completes it.
            let server = LocalServer::start(200, "9", Some(Arc::new(Notify::new()))).await?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(TestAuthenticationProvider::new(
                    "synthetic-test-session",
                    Authorization::bearer("synthetic-test-credential")?,
                )?),
                scope,
            );
            let request = server
                .request(Method::POST)?
                .body("synthetic mutation")
                .transport_timeout(Duration::from_millis(500));
            let cleanup_path = executor.cache()?.root().join("owed-cleanup.txt");
            let execution = executor.deferred(
                "retain timed-out mutation and finish its required cleanup",
                async |child| {
                    let result = request.receive::<u64>(&child).await;
                    // SDK mutations similarly owe invalidation/journaling after
                    // an ambiguous network failure, even when already cancelled.
                    tokio::fs::write(&cleanup_path, "completed").await?;
                    result
                },
            );
            let control = async {
                server.observed.notified().await;
                token.request_cancel("cancel after the mutation reached the local peer");
            };
            // A test-only watchdog exposes a missing transport deadline without
            // making timeout-by-dropping the production request the success path.
            let (result, ()) = tokio::time::timeout(Duration::from_secs(10), async {
                tokio::join!(execution, control)
            })
            .await?;
            let error = result.unwrap_err();
            assert!(error.downcast_ref::<reqwest::Error>().unwrap().is_timeout());
            assert_eq!(std::fs::read_to_string(cleanup_path)?, "completed");
            assert_eq!(server.requests.load(Ordering::SeqCst), 1);
            let root = executor.cache()?.root();
            assert_eq!(files_named(root, "body.json")?.len(), 1);
            assert_eq!(files_named(root, "error.txt")?.len(), 1);
            assert_eq!(files_named(root, "manifest.json")?.len(), 1);
            assert!(files_named(root, "response.body.json")?.is_empty());
            assert!(files_named(root, "selection.json")?.is_empty());
            Ok(())
        })
        .await
}

#[tokio::test]
async fn failures_keep_http_metadata_and_raw_artifacts_without_becoming_hits() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            let server = LocalServer::start(429, "{\"synthetic\":true}", None).await?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(TestAuthenticationProvider::new(
                    "synthetic-test-session",
                    Authorization::bearer("synthetic-test-credential")?,
                )?),
                scope,
            );
            for _ in 0..2 {
                let error = server
                    .request(Method::GET)?
                    .receive_cached::<u64>(&executor, CacheOperationOwner::of::<Operation>())
                    .await
                    .unwrap_err();
                let error = error.downcast_ref::<RestHttpError>().unwrap();
                assert_eq!(error.status, http::StatusCode::TOO_MANY_REQUESTS);
                assert_eq!(error.headers.retry_after(), Some(Duration::from_secs(1)));
            }
            assert_eq!(server.requests.load(Ordering::SeqCst), 2);
            assert_eq!(
                files_named(executor.cache()?.root(), "response.body.json")?.len(),
                2
            );
            assert!(files_named(executor.cache()?.root(), "selection.json")?.is_empty());
            Ok(())
        })
        .await
}

#[tokio::test]
async fn ndjson_decode_errors_include_the_failed_frame_only_for_ollama() -> Result<()> {
    #[derive(Facet)]
    struct Frame {
        message: String,
    }

    const RESPONSE: &str = concat!(
        r#"{"message":"synthetic-valid-frame"}"#,
        "\n",
        r#"{"message":{"name":"synthetic-invalid-tool"}}"#,
        "\n",
    );
    let failed_frame = RESPONSE.lines().nth(1).unwrap();

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let server = LocalServer::start(200, RESPONSE, None).await?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );

            for service in [RestService::Ollama, RestService::AzureRetailPrices] {
                let mut messages = Vec::new();
                let error = RestRequest::from_method_and_url_for_service(
                    Method::POST,
                    server.url.clone(),
                    service,
                )?
                .cancellation_safe()
                .receive_ndjson::<Frame>(&executor, RESPONSE.len(), |frame| {
                    messages.push(frame.message);
                    Ok(())
                })
                .await
                .unwrap_err();
                let report = format!("{error:#}");
                assert_eq!(messages, ["synthetic-valid-frame"]);
                assert!(report.contains("NDJSON frame 2"));
                assert!(report.contains(&format!("{} bytes", failed_frame.len())));
                assert!(report.contains("schema path"));
                assert!(report.contains("byte offset"));
                if service == RestService::Ollama {
                    assert!(report.contains(failed_frame));
                    assert!(!report.contains("synthetic-valid-frame"));
                } else {
                    assert!(!report.contains("synthetic-invalid-tool"));
                }
            }

            assert_eq!(server.requests.load(Ordering::SeqCst), 2);
            assert!(
                std::fs::read_dir(executor.cache()?.root())?
                    .next()
                    .is_none()
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn ndjson_http_errors_expose_only_bounded_mapped_details() -> Result<()> {
    #[derive(Facet)]
    struct ErrorBody {
        code: String,
    }

    const ERROR_BODY: &str =
        r#"{"code":"model-rejected","private":"synthetic-private-response-detail"}"#;
    const REQUEST_BODY: &str = r#"{"prompt":"synthetic-private-request-text"}"#;
    const MALFORMED_BODY: &str = r#"{"code":"synthetic-private-malformed-body""#;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(TestAuthenticationProvider::new(
                    "synthetic-test-session",
                    Authorization::bearer("synthetic-test-credential")?,
                )?),
                scope,
            );

            for (body, limit, mapped) in [
                (ERROR_BODY, ERROR_BODY.len(), true),
                (ERROR_BODY, ERROR_BODY.len() - 1, false),
                (MALFORMED_BODY, MALFORMED_BODY.len(), false),
            ] {
                let server = LocalServer::start(400, body, None).await?;
                let error = server
                    .request(Method::POST)?
                    .use_cache(None)
                    .cancellation_safe()
                    .body(REQUEST_BODY)
                    .receive_ndjson_with_http_error::<u64, ErrorBody>(
                        &executor,
                        64,
                        limit,
                        |_| panic!("an HTTP error cannot emit an NDJSON frame"),
                        |error, source| {
                            source.wrap_err(format!("synthetic stream rejected: {}", error.code))
                        },
                    )
                    .await
                    .unwrap_err();
                assert_eq!(
                    error.downcast_ref::<RestHttpError>().unwrap().status,
                    http::StatusCode::BAD_REQUEST
                );
                let report = format!("{error:#}");
                assert_eq!(
                    report.contains("synthetic stream rejected: model-rejected"),
                    mapped
                );
                assert!(!format!("{error:?}").contains("synthetic-private-"));
                assert_eq!(server.requests.load(Ordering::SeqCst), 1);
            }
            assert!(
                std::fs::read_dir(executor.cache()?.root())?
                    .next()
                    .is_none()
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn bounded_private_body_reads_enforce_limits_and_leave_no_artifacts() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let body = "synthetic private response";
            let server = LocalServer::start(200, body, None).await?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(TestAuthenticationProvider::new(
                    "synthetic-test-session",
                    Authorization::bearer("synthetic-test-credential")?,
                )?),
                scope,
            );

            let request = server.request(Method::GET)?.use_cache(None);
            let bytes = request
                .clone()
                .receive_limited_bytes(&executor, body.len())
                .await?;
            assert_eq!(bytes, body.as_bytes());

            let error = request
                .receive_limited_bytes(&executor, body.len() - 1)
                .await
                .unwrap_err();
            assert!(error.to_string().contains("byte limit"));
            assert!(!format!("{error:?}").contains(body));
            assert!(
                std::fs::read_dir(executor.cache()?.root())?
                    .next()
                    .is_none()
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn disabled_artifact_retention_preserves_transport_http_and_decode_errors() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            let authentication = Arc::new(TestAuthenticationProvider::new(
                "synthetic-test-session",
                Authorization::bearer("synthetic-test-credential")?,
            )?);
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                authentication.clone(),
                scope,
            );

            let server = LocalServer::start(200, "not-a-u64", None).await?;
            let decode_error = server
                .request(Method::GET)?
                .artifact_retention(ArtifactRetention::Disabled)
                .receive::<u64>(&executor)
                .await
                .unwrap_err();
            let decode_report = format!("{decode_error:#}");
            assert!(
                decode_report.contains("Deserializing REST response into u64"),
                "{decode_report}"
            );
            assert!(!decode_report.contains("sensitive REST execution failed"));

            let error_server = LocalServer::start(503, "unavailable", None).await?;
            let http_error = error_server
                .request(Method::GET)?
                .artifact_retention(ArtifactRetention::Disabled)
                .receive::<u64>(&executor)
                .await
                .unwrap_err();
            assert_eq!(
                http_error.downcast_ref::<RestHttpError>().unwrap().status,
                http::StatusCode::SERVICE_UNAVAILABLE
            );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
            let closed_addr = listener.local_addr()?;
            drop(listener);
            let refused = RestRequest::from_method_and_url_for_service(
                Method::GET,
                format!("http://{closed_addr}/api/tags").parse()?,
                RestService::Ollama,
            )?
            .artifact_retention(ArtifactRetention::Disabled)
            .receive::<u64>(&executor)
            .await
            .unwrap_err();
            assert!(
                refused.chain().any(|cause| {
                    cause
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|err| err.kind() == std::io::ErrorKind::ConnectionRefused)
                }),
                "{refused:?}"
            );
            assert!(
                std::fs::read_dir(executor.cache()?.root())?
                    .next()
                    .is_none()
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn sensitive_failures_and_credential_header_rejection_leave_no_artifacts() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            let server = LocalServer::start(200, "synthetic-private-body", None).await?;
            let authentication = Arc::new(TestAuthenticationProvider::new(
                "synthetic-test-session",
                Authorization::bearer("synthetic-test-credential")?,
            )?);
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                authentication.clone(),
                scope,
            );
            let error = server
                .request(Method::GET)?
                .artifact_retention(ArtifactRetention::Redacted)
                .receive::<u64>(&executor)
                .await
                .unwrap_err();
            let report = format!("{error:?}");
            assert!(!report.contains("synthetic-private-body"));
            assert!(
                report.contains("redacted REST response could not be decoded")
                    && report.contains("u64"),
                "{report}"
            );

            let error_server = LocalServer::start(403, "synthetic-private-forbidden", None).await?;
            let http_error = error_server
                .request(Method::GET)?
                .artifact_retention(ArtifactRetention::Redacted)
                .receive::<u64>(&executor)
                .await
                .unwrap_err();
            assert_eq!(
                http_error.downcast_ref::<RestHttpError>().unwrap().status,
                http::StatusCode::FORBIDDEN
            );
            assert!(!format!("{http_error:?}").contains("synthetic-private-forbidden"));

            assert!(
                std::fs::read_dir(executor.cache()?.root())?
                    .next()
                    .is_none()
            );
            let error = server
                .request(Method::GET)?
                .headers(RequestHeaders::from_header(
                    "Authorization",
                    "Bearer synthetic-override",
                )?)
                .receive_raw(&executor)
                .await
                .unwrap_err();
            assert!(error.to_string().contains("executor"));
            assert_eq!(authentication.authorizations.load(Ordering::SeqCst), 2);
            assert_eq!(server.requests.load(Ordering::SeqCst), 1);
            assert!(
                std::fs::read_dir(executor.cache()?.root())?
                    .next()
                    .is_none()
            );
            Ok(())
        })
        .await
}
