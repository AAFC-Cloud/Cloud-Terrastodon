use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_ollama_types::OllamaImage;
use eyre::Result;
use eyre::WrapErr;
use std::path::Path;
use std::path::PathBuf;
use tokio::fs::File;
use tokio::io::AsyncReadExt;

pub(crate) const MAX_IMAGES_PER_MESSAGE: usize = 4;
const MAX_IMAGE_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) async fn read_ollama_images(
    paths: &[PathBuf],
    executor: &CloudTerrastodonExecutor,
) -> Result<Vec<OllamaImage>> {
    eyre::ensure!(
        paths.len() <= MAX_IMAGES_PER_MESSAGE,
        "attach no more than {MAX_IMAGES_PER_MESSAGE} images per message"
    );
    let mut images = Vec::with_capacity(paths.len());
    for path in paths {
        images.push(read_ollama_image(path, executor).await?);
    }
    Ok(images)
}

pub(crate) async fn read_ollama_image(
    path: &Path,
    executor: &CloudTerrastodonExecutor,
) -> Result<OllamaImage> {
    executor
        .cancellable_scope(async move |_| {
            let metadata = tokio::fs::metadata(path).await?;
            eyre::ensure!(metadata.is_file(), "an image must be a regular file");
            eyre::ensure!(
                metadata.len() <= MAX_IMAGE_BYTES,
                "image exceeds the 16 MiB limit"
            );
            let mut bytes = Vec::with_capacity(metadata.len() as usize);
            File::open(path)
                .await?
                .take(MAX_IMAGE_BYTES + 1)
                .read_to_end(&mut bytes)
                .await?;
            // The file can grow after its metadata was read.
            eyre::ensure!(
                bytes.len() as u64 <= MAX_IMAGE_BYTES,
                "image exceeds the 16 MiB limit"
            );
            eyre::ensure!(
                bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                    || bytes.starts_with(b"\xff\xd8\xff")
                    || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")),
                "file must contain a PNG, JPEG, or WebP image"
            );
            OllamaImage::from_bytes(&bytes)
        })
        .await
        .wrap_err_with(|| format!("reading Ollama image {}", path.display()))
}
