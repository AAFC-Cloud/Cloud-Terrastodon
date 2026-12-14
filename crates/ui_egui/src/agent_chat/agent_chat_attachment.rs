use crate::file_drag_and_drop::file_drop_position;
use arboard::Clipboard;
use arboard::Error::ContentNotAvailable;
use arboard::ImageData;
use cloud_terrastodon_ollama_types::OllamaImage;
use eframe::egui::Align2;
use eframe::egui::Color32;
use eframe::egui::ColorImage;
use eframe::egui::Context;
use eframe::egui::Event;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::LayerId;
use eframe::egui::Order;
use eframe::egui::RawInput;
use eframe::egui::Rect;
use eframe::egui::TextStyle;
use eframe::egui::TextureHandle;
use eframe::egui::TextureOptions;
use eframe::egui::Ui;
use eyre::OptionExt;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use image::DynamicImage;
use image::ImageFormat;
use image::ImageReader;
use image::RgbaImage;
use std::fs::File;
use std::io::Cursor;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;

/// The composer's ordered Ollama attachment and a separately sized GUI thumbnail.
pub(crate) struct AgentChatAttachment {
    pub image: OllamaImage,
    pub thumbnail: TextureHandle,
}

impl AgentChatAttachment {
    const MAX_IMAGE_PIXELS: u64 = 12_000_000;
    const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;

    pub(crate) fn note_paste_shortcut(ctx: &Context, raw: &RawInput) {
        let id = Id::new("agent_chat_paste_target");
        let focused = ctx.memory(|memory| memory.focused());
        let (previously_focused, mut plain_v_held) =
            ctx.input(|input| (input.focused, input.key_down(Key::V)));
        let mut paste = false;
        if focused.is_some() && previously_focused && raw.focused {
            for event in &raw.events {
                match event {
                    Event::WindowFocused(_) => break,
                    Event::Key {
                        key: Key::V,
                        pressed,
                        ..
                    } => {
                        // egui-winit consumes paste key-downs and only forwards successful text
                        // pastes. An unmatched V release also arrives for image-only clipboards.
                        // This also works when Control is released before V.
                        paste |= !*pressed && !plain_v_held;
                        plain_v_held = *pressed;
                    }
                    _ => {}
                }
            }
        }
        ctx.data_mut(|data| {
            data.remove::<Id>(id);
            if let Some(target) = focused.filter(|_| paste) {
                data.insert_temp(id, target);
            }
        });
    }

    pub(super) fn take_paste_shortcut(ui: &Ui, composer_id: Id) -> bool {
        ui.ctx().data_mut(|data| {
            let id = Id::new("agent_chat_paste_target");
            if data.get_temp::<Id>(id) != Some(composer_id) {
                return false;
            }
            data.remove::<Id>(id);
            true
        })
    }

    pub(super) fn from_clipboard(ctx: &Context, available: usize) -> Result<Vec<Self>> {
        let mut clipboard = Clipboard::new().wrap_err("could not open the clipboard")?;
        // Egui has already handled a clipboard that contains text.
        match clipboard.get_text() {
            Ok(text) if !text.is_empty() => return Ok(Vec::new()),
            Ok(_) | Err(ContentNotAvailable) => {}
            Err(error) => return Err(error).wrap_err("could not inspect clipboard text"),
        }
        match clipboard.get().file_list() {
            Ok(paths) => {
                let images: Vec<_> = paths
                    .iter()
                    .filter(|path| Self::is_image_path(path))
                    .collect();
                if !images.is_empty() {
                    ensure!(
                        images.len() <= available,
                        "this thread has room for {available} more images"
                    );
                    return images
                        .into_iter()
                        .map(|path| Self::from_file(ctx, path))
                        .collect();
                }
            }
            Err(ContentNotAvailable) => {}
            Err(error) => return Err(error).wrap_err("could not read clipboard files"),
        }
        match clipboard.get_image() {
            Ok(image) => {
                ensure!(available > 0, "this thread has no room for another image");
                Ok(vec![Self::from_pixels(ctx, image)?])
            }
            Err(ContentNotAvailable) => Ok(Vec::new()),
            Err(error) => Err(error).wrap_err("could not read the clipboard image"),
        }
    }

    pub(super) fn from_file(ctx: &Context, path: &Path) -> Result<Self> {
        Self::read_file(ctx, path).wrap_err_with(|| format!("attaching {}", path.display()))
    }

    fn read_file(ctx: &Context, path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        let metadata = file.metadata()?;
        ensure!(metadata.is_file(), "expected an image file");
        ensure!(
            metadata.len() <= Self::MAX_IMAGE_BYTES as u64,
            "image exceeds 16 MiB"
        );
        let mut bytes = Vec::new();
        file.take(Self::MAX_IMAGE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        Self::from_bytes(ctx, bytes)
    }

    fn from_bytes(ctx: &Context, bytes: Vec<u8>) -> Result<Self> {
        ensure!(bytes.len() <= Self::MAX_IMAGE_BYTES, "image exceeds 16 MiB");
        let format = image::guess_format(&bytes)?;
        ensure!(
            matches!(format, ImageFormat::Png | ImageFormat::Jpeg),
            "expected a PNG or JPEG image"
        );
        let reader = ImageReader::with_format(Cursor::new(&bytes), format);
        let (width, height) = reader.into_dimensions()?;
        Self::check_dimensions(u64::from(width), u64::from(height))?;
        let source = ImageReader::with_format(Cursor::new(&bytes), format).decode()?;
        Self::from_image(ctx, &bytes, source)
    }

    pub(super) fn thumbnails(
        ui: &mut Ui,
        message: &cloud_terrastodon_shell::agent_chat::ChatMessage,
    ) -> Vec<TextureHandle> {
        if message.message.images.is_empty() {
            return vec![];
        }
        let key = ui.make_persistent_id(("chat-thumbnails", message.id, message.created_at));
        if let Some(handles) = ui.data(|d| d.get_temp::<Vec<TextureHandle>>(key)) {
            return handles;
        }
        let mut handles = vec![];
        for image in &message.message.images {
            match image
                .bytes()
                .and_then(|bytes| Self::from_bytes(ui.ctx(), bytes))
            {
                Ok(a) => handles.push(a.thumbnail),
                Err(e) => {
                    ui.weak(format!("Attachment unavailable · {e}"));
                }
            }
        }
        ui.data_mut(|d| d.insert_temp(key, handles.clone()));
        handles
    }

    pub(super) fn take_dropped_images(ctx: &Context, pane_rect: Rect) -> Vec<PathBuf> {
        if !file_drop_position(ctx).is_some_and(|position| pane_rect.contains(position)) {
            return Vec::new();
        }
        let (hovering, paths) = ctx.input_mut(|input| {
            let hovering = input
                .raw
                .hovered_files
                .iter()
                .any(|file| file.path.as_deref().is_some_and(Self::is_image_path));
            if hovering {
                input.raw.hovered_files.clear();
            }
            let mut paths = Vec::new();
            input.raw.dropped_files.retain(|file| {
                let path = file.path();
                if Self::is_image_path(path) {
                    paths.push(path.to_owned());
                    false
                } else {
                    true
                }
            });
            (hovering, paths)
        });
        if hovering {
            let painter =
                ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("agent_chat_drop")));
            painter.rect_filled(pane_rect, 0.0, Color32::from_black_alpha(192));
            painter.text(
                pane_rect.center(),
                Align2::CENTER_CENTER,
                "Drop to attach images",
                TextStyle::Heading.resolve(&ctx.global_style()),
                Color32::WHITE,
            );
        }
        paths
    }

    fn is_image_path(path: &Path) -> bool {
        ImageFormat::from_path(path)
            .is_ok_and(|format| matches!(format, ImageFormat::Png | ImageFormat::Jpeg))
    }

    fn check_dimensions(width: u64, height: u64) -> Result<()> {
        ensure!(
            width != 0 && height != 0 && width.saturating_mul(height) <= Self::MAX_IMAGE_PIXELS,
            "images must contain between one and 12 million pixels"
        );
        Ok(())
    }

    fn from_pixels(ctx: &Context, clipboard: ImageData<'_>) -> Result<Self> {
        Self::check_dimensions(clipboard.width as u64, clipboard.height as u64)?;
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
        ensure!(png.len() <= Self::MAX_IMAGE_BYTES, "image exceeds 16 MiB");
        Self::from_image(ctx, &png, source)
    }

    fn from_image(ctx: &Context, bytes: &[u8], source: DynamicImage) -> Result<Self> {
        let image = OllamaImage::from_bytes(bytes)?;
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
