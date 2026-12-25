use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasImageInput;
use cloud_terrastodon_excalidraw::CanvasRaster;
use eyre::Result;
use std::path::PathBuf;
use tokio::sync::Semaphore;

/// Three concurrent 3840 × 2160 encoders hold about 95 MiB of RGBA.
/// One additional clipboard image can be captured while every encoder is
/// busy. File paths can wait for a slot without allocating any pixels.
static ENCODERS: Semaphore = Semaphore::const_new(3);
static CAPTURE_AHEAD: Semaphore = Semaphore::const_new(1);

pub(super) enum CanvasImageSource {
    File(PathBuf),
    Clipboard(Box<dyn FnOnce() -> Result<Option<CanvasRaster>> + Send>),
    Captured(CanvasRaster),
}

impl CanvasImageSource {
    pub async fn prepare<T: Send + 'static>(
        self,
        scope: &CancellationScope,
        on_slot: impl FnMut() -> bool,
        save: impl FnOnce(CanvasImageInput) -> Result<T> + Send + 'static,
    ) -> Result<Option<T>> {
        self.with_slots(scope, &ENCODERS, &CAPTURE_AHEAD, on_slot, save)
            .await
    }

    /// Waiting for capacity is cancellable. Only a dispatched blocking
    /// operation needs to finish before its tracked scope can shut down.
    async fn with_slots<T: Send + 'static>(
        self,
        scope: &CancellationScope,
        encoders: &Semaphore,
        capture_ahead: &Semaphore,
        mut on_slot: impl FnMut() -> bool,
        save: impl FnOnce(CanvasImageInput) -> Result<T> + Send + 'static,
    ) -> Result<Option<T>> {
        // Keep the original FIFO wait alive during an early capture. If it
        // rejoins at the back, one paste can block all later durable edits.
        let encoder = encoders.acquire();
        tokio::pin!(encoder);
        let (_permit, source) = match self {
            Self::Clipboard(capture) => tokio::select! {
                // A slow capture can still own the extra buffer after an
                // encoder frees up. Take whichever slot becomes available.
                biased;
                slot = &mut encoder => (slot?, Self::Clipboard(capture)),
                ahead = capture_ahead.acquire() => {
                    let _ahead = ahead?;
                    if !on_slot() {
                        return Ok(None);
                    }
                    let raw = scope
                        .deferred("Capturing a canvas image", async move |_| {
                            tokio::task::spawn_blocking(capture).await?
                        })
                        .await?;
                    let Some(raw) = raw else {
                        return Ok(None);
                    };
                    (encoder.await?, Self::Captured(raw))
                }
            },
            source => (encoder.await?, source),
        };
        if !on_slot() {
            return Ok(None);
        }
        scope
            .deferred("Preparing a canvas image", async move |_| {
                tokio::task::spawn_blocking(move || {
                    let input = match source {
                        Self::File(path) => CanvasImageInput::read(&path)?,
                        Self::Clipboard(capture) => {
                            let Some(pixels) = capture()? else {
                                return Ok(None);
                            };
                            CanvasImageInput::from(pixels)
                        }
                        Self::Captured(pixels) => CanvasImageInput::from(pixels),
                    };
                    save(input).map(Some)
                })
                .await?
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use teamy_cancellation::CancellationError;
    use teamy_cancellation::CancellationToken;
    use tokio::sync::oneshot;
    use tokio::time::timeout;

    #[tokio::test]
    async fn clipboard_capture_can_precede_encoder_admission() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let encoders = Semaphore::new(3);
                let busy = encoders.acquire_many(3).await?;
                let ahead = Semaphore::new(1);
                let (tx, rx) = oneshot::channel();
                let source = CanvasImageSource::Clipboard(Box::new(move || {
                    let pixels = CanvasRaster::from_rgba(8, 5, vec![58; 8 * 5 * 4])?;
                    tx.send(()).unwrap();
                    Ok(Some(pixels))
                }));
                let save =
                    source.with_slots(&scope, &encoders, &ahead, || true, |input| Ok(input.size()));
                tokio::pin!(save);
                tokio::select! {
                    result = &mut save => panic!("Encoding started without a permit: {result:?}"),
                    captured = timeout(Duration::from_secs(5), rx) => captured??,
                }
                assert_eq!(ahead.available_permits(), 0);
                drop(busy);
                assert_eq!(save.await?, Some([8, 5]));
                assert_eq!(ahead.available_permits(), 1);
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn capturing_ahead_keeps_the_encoder_queue_position_for_ordered_saves() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let encoders = Semaphore::new(1);
                let busy = encoders.acquire().await?;
                let ahead = Semaphore::new(1);
                let (entered, wait) = oneshot::channel();
                let (resume, block) = std::sync::mpsc::sync_channel(1);
                let source = CanvasImageSource::Clipboard(Box::new(move || {
                    entered.send(()).unwrap();
                    block.recv_timeout(Duration::from_secs(5))?;
                    CanvasRaster::from_rgba(2, 1, vec![33; 8]).map(Some)
                }));
                let early = source.with_slots(&scope, &encoders, &ahead, || true, |input| Ok(input.size()));
                tokio::pin!(early);
                tokio::select! {
                    done = &mut early => panic!("Capture did not wait: {done:?}"),
                    ready = timeout(Duration::from_secs(5), wait) => ready??,
                }
                // A later paste reaches the same encoder while the earlier
                // capture owns the one extra RGBA buffer.
                let later = encoders.acquire();
                tokio::pin!(later);
                tokio::select! {
                    biased;
                    _ = &mut later => panic!("No encoder should be available yet"),
                    _ = tokio::task::yield_now() => {}
                }
                resume.send(())?;
                drop(busy);
                tokio::select! {
                    biased;
                    _ = &mut later => panic!("A later image overtook the pending capture"),
                    saved = timeout(Duration::from_secs(5), &mut early) => assert_eq!(saved??, Some([2, 1])),
                }
                drop(timeout(Duration::from_secs(5), later).await??);
                assert_eq!(ahead.available_permits(), 1);
                assert_eq!(encoders.available_permits(), 1);
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn a_free_encoder_is_used_while_an_earlier_capture_is_still_waiting() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let encoders = Semaphore::new(1);
                let busy = encoders.acquire().await?;
                let ahead = Semaphore::new(1);
                let delayed = ahead.acquire().await?;
                let source = CanvasImageSource::Clipboard(Box::new(|| {
                    CanvasRaster::from_rgba(1, 2, vec![129; 8]).map(Some)
                }));
                let save =
                    source.with_slots(&scope, &encoders, &ahead, || true, |input| Ok(input.size()));
                tokio::pin!(save);
                tokio::select! {
                    biased;
                    result = &mut save => panic!("No slot was free: {result:?}"),
                    _ = tokio::task::yield_now() => {}
                }
                drop(busy);
                assert_eq!(timeout(Duration::from_secs(5), save).await??, Some([1, 2]));
                drop(delayed);
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn cancellation_interrupts_the_wait_for_a_file_slot() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let (cancel, work) = scope.cancellable_child_scope(async move |child| {
                    CanvasImageSource::File(PathBuf::new())
                        .with_slots(
                            &child,
                            &Semaphore::new(0),
                            &Semaphore::new(1),
                            || true,
                            |input| Ok(input.size()),
                        )
                        .await
                });
                tokio::pin!(work);
                tokio::select! {
                    biased;
                    result = &mut work => panic!("A queued file started early: {result:?}"),
                    _ = tokio::task::yield_now() => {}
                }
                cancel.request_cancel("Stop test imports");
                let error = timeout(Duration::from_secs(3), work).await?.unwrap_err();
                assert!(
                    error.downcast_ref::<CancellationError>().is_some(),
                    "{error:#}"
                );
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn an_abandoned_request_neither_captures_nor_saves() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let source =
                    CanvasImageSource::Clipboard(Box::new(|| panic!("Unexpected capture")));
                let size = source
                    .prepare(&scope, || false, |input| Ok(input.size()))
                    .await?;
                assert_eq!(size, None);
                Ok(())
            })
            .await
    }
}
