use cloud_terrastodon_shell::WindowReply;
use eframe::egui::ColorImage;
use eframe::egui::Context;
use eframe::egui::Event;
use eframe::egui::RawInput;
use eframe::egui::UserData;
use eframe::egui::ViewportCommand;
use eyre::Result;
use eyre::ensure;
use image::ImageEncoder;
use std::sync::Mutex;
use tokio::runtime::Handle;
use tokio::sync::oneshot;

/// Correlate each captured frame to the caller that requested it, including
/// concurrent captures and cancelled requests.
pub(crate) struct WindowCapture {
    region: Option<[u32; 4]>,
    reply: Mutex<Option<oneshot::Sender<WindowReply>>>,
}

impl WindowCapture {
    pub(crate) fn request(
        ctx: &Context,
        region: Option<[u32; 4]>,
        reply: oneshot::Sender<WindowReply>,
    ) {
        ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::new(Self {
            region,
            reply: Mutex::new(Some(reply)),
        })));
    }

    pub(crate) fn on_input(input: &RawInput) {
        for event in &input.events {
            if let Event::Screenshot {
                user_data, image, ..
            } = event
                && let Some(capture) = user_data
                    .data
                    .as_ref()
                    .and_then(|data| data.downcast_ref::<Self>())
                && let Ok(mut slot) = capture.reply.lock()
                && let Some(reply) = slot.take()
                && !reply.is_closed()
            {
                let image = image.clone();
                let region = capture.region;
                let encode_frame = move || match encode(&image, region) {
                    Ok(bytes) => WindowReply::Png(bytes),
                    Err(error) => WindowReply::Error(format!("{error:#}")),
                };
                match Handle::try_current() {
                    Ok(handle) => {
                        handle.spawn_blocking(move || {
                            let _ = reply.send(encode_frame());
                        });
                    }
                    #[cfg(not(test))]
                    Err(error) => {
                        let _ = reply.send(WindowReply::Error(format!(
                            "Cannot start capture: {error:#}"
                        )));
                    }
                    #[cfg(test)]
                    Err(_) => {
                        let _ = reply.send(encode_frame());
                    }
                }
            }
        }
    }
}

fn encode(image: &ColorImage, region: Option<[u32; 4]>) -> Result<Vec<u8>> {
    let [w, h] = image.size;
    let [x, y, width, height] = region.unwrap_or([0, 0, w.try_into()?, h.try_into()?]);
    ensure!(
        width > 0
            && height > 0
            && x.checked_add(width).is_some_and(|r| r as usize <= w)
            && y.checked_add(height).is_some_and(|b| b as usize <= h),
        "Capture region outside {w} × {h} image"
    );
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for row in y..y + height {
        let start = row as usize * w + x as usize;
        for pixel in &image.pixels[start..start + width as usize] {
            pixels.extend_from_slice(&pixel.to_srgba_unmultiplied());
        }
    }
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes).write_image(
        &pixels,
        width,
        height,
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_bounds_and_coordinates() -> Result<()> {
        let image = ColorImage::from_rgb([2, 1], &[255, 0, 0, 0, 255, 0]);
        let cropped = image::load_from_memory(&encode(&image, Some([1, 0, 1, 1]))?)?.to_rgba8();
        assert_eq!(cropped.as_raw(), &[0, 255, 0, 255]);
        assert!(encode(&image, Some([u32::MAX, 0, 1, 1])).is_err());
        assert!(encode(&image, Some([0, 0, 0, 1])).is_err());
        Ok(())
    }
}
