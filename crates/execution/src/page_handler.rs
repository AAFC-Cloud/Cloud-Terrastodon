use eyre::Result;
use facet::Facet;
use facet_reflect::Peek;
use facet_value::Value;
use facet_value::peek_to_value;
use std::sync::Arc;

tokio::task_local! {
    static PAGE_HANDLER: Box<dyn Fn(Vec<Value>) -> Result<()> + Send + Sync>;
}

/// Deliver the selected operation's decoded pages to its current stream.
/// The scope follows this future only. A nested command can install its own
/// handler without publishing unrelated requests made by the same job.
pub async fn with_page_handler<T>(
    handler: impl Fn(Vec<Value>) -> Result<()> + Send + Sync + 'static,
    future: impl Future<Output = T>,
) -> T {
    PAGE_HANDLER.scope(Box::new(handler), future).await
}

/// Skip reflection and observer allocation for callers consuming the final list.
pub fn has_page_handler() -> bool {
    PAGE_HANDLER.try_with(|_| ()).is_ok()
}

/// Preserve batch boundaries for transport and individual objects for readers.
pub fn publish_page<T: Facet<'static>>(rows: &[Arc<T>]) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    PAGE_HANDLER
        .try_with(|handler| {
            let page = rows
                .iter()
                .map(|row| peek_to_value(Peek::new(row.as_ref())))
                .collect::<Result<Vec<_>, _>>()?;
            handler(page)
        })
        .unwrap_or(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stream_pages_arrive_before_completion_and_survive_later_failure() -> Result<()> {
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let (finish, release) = tokio::sync::oneshot::channel::<()>();
        let producer = with_page_handler(
            move |page| {
                sender.send(page)?;
                Ok(())
            },
            async move {
                publish_page(&[Arc::new(1u32), Arc::new(2u32)])?;
                release.await?;
                Err::<(), _>(eyre::eyre!("page two failed"))
            },
        );
        let consume = async {
            let page = receiver.recv().await.unwrap();
            assert_eq!(page, vec![Value::from(1u32), Value::from(2u32)]);
            finish.send(()).unwrap();
        };
        let (result, ()) = tokio::join!(producer, consume);
        assert_eq!(result.unwrap_err().to_string(), "page two failed");
        assert!(!has_page_handler());
        Ok(())
    }
}
