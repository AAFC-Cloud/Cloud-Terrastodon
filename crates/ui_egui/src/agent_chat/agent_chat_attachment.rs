use cloud_terrastodon_ollama_types::OllamaImage;
use eframe::egui::ColorImage;
use eframe::egui::Context;
use eframe::egui::TextureHandle;
use eframe::egui::TextureOptions;
use eyre::OptionExt;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use image::DynamicImage;
use image::ImageFormat;
use image::RgbaImage;
use std::io::Cursor;

/// The composer's ordered Ollama attachment and a separately sized GUI thumbnail.
pub(super) struct AgentChatAttachment {
    pub image: OllamaImage,
    pub thumbnail: TextureHandle,
}

impl AgentChatAttachment {
    pub(super) fn paste(ctx: &Context) -> Result<Self> {
        let clipboard = arboard::Clipboard::new()
            .wrap_err("could not open the clipboard")?
            .get_image()
            .wrap_err("clipboard does not contain an available image")?;
        ensure!(
            clipboard.width != 0
                && clipboard.height != 0
                && clipboard.width.saturating_mul(clipboard.height) <= 12_000_000,
            "clipboard images must contain between one and 12 million pixels"
        );
        let source = DynamicImage::ImageRgba8(
            RgbaImage::from_raw(
                clipboard.width.try_into()?,
                clipboard.height.try_into()?,
                clipboard.bytes.into_owned(),
            )
            .ok_or_eyre("clipboard pixel data do not match the image size")?,
        );
        let mut png = Cursor::new(Vec::new());
        source.write_to(&mut png, ImageFormat::Png)?;
        let png = png.into_inner();
        ensure!(
            png.len() <= 16 * 1024 * 1024,
            "clipboard image exceeds 16 MiB"
        );
        let image = OllamaImage::from_bytes(&png)?;
        let thumbnail = source.thumbnail(96, 64).into_rgba8();
        let thumbnail = ctx.load_texture(
            "agent-chat-attachment",
            ColorImage::from_rgba_unmultiplied(
                [thumbnail.width() as usize, thumbnail.height() as usize],
                thumbnail.as_raw(),
            ),
            TextureOptions::LINEAR,
        );
        Ok(Self { image, thumbnail })
    }
}
