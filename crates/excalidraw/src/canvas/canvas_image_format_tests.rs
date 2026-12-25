use super::CanvasAssetDigest;
use super::CanvasDocument;
use super::CanvasExportOptions;
use super::CanvasImage;
use super::CanvasImageMime;
use super::CanvasRaster;
use super::CanvasScene;
use super::CanvasStore;
use super::JsonCanvas;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use eyre::Result;
use image::DynamicImage;
use image::Frame;
use image::ImageFormat;
use image::Rgba;
use image::RgbaImage;
use image::codecs::gif::GifEncoder;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use teamy_cancellation::CancellationToken;

const FIRST: [u8; 4] = [210, 52, 94, 255];
const SECOND: [u8; 4] = [55, 122, 218, 255];

fn pixels(color: [u8; 4]) -> RgbaImage {
    RgbaImage::from_pixel(16, 16, Rgba(color))
}

fn source(format: ImageFormat) -> Result<Vec<u8>> {
    let mut bytes = Cursor::new(Vec::new());
    match format {
        ImageFormat::Gif => {
            let mut encoder = GifEncoder::new(&mut bytes);
            for color in [FIRST, SECOND] {
                encoder.encode_frame(Frame::new(pixels(color)))?;
            }
        }
        ImageFormat::Png => {
            let mut encoder = png::Encoder::new(&mut bytes, 16, 16);
            encoder.set_animated(2, 0)?;
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header()?;
            for color in [FIRST, SECOND] {
                writer.write_image_data(pixels(color).as_raw())?;
            }
            writer.finish()?;
        }
        _ => DynamicImage::ImageRgba8(pixels(FIRST)).write_to(&mut bytes, format)?,
    }
    Ok(bytes.into_inner())
}

#[test]
fn portable_exports_keep_the_original_stream_and_flattened_exports_show_the_still() -> Result<()> {
    for (format, ext, mime) in [
        (ImageFormat::Gif, "GIF", CanvasImageMime::Gif),
        (ImageFormat::WebP, "webp", CanvasImageMime::Webp),
        (ImageFormat::Bmp, "bmp", CanvasImageMime::Bmp),
        (ImageFormat::Ico, "ico", CanvasImageMime::Ico),
        (ImageFormat::Png, "apng", CanvasImageMime::Png),
        (ImageFormat::Jpeg, "jfif", CanvasImageMime::Jpeg),
    ] {
        let temp = tempfile::tempdir()?;
        let store = CanvasStore::new(temp.path().join("store"));
        let path = temp.path().join(format!("source.{ext}"));
        let bytes = source(format)?;
        fs::write(&path, &bytes)?;
        assert!(CanvasImageMime::raster_path(&path));
        let image = CanvasImage::read(&store.assets(), &path)?;
        assert_eq!(*image.digest(), CanvasAssetDigest::of(&bytes));
        assert_eq!(image.size(), [16, 16]);
        let blank = store.create("Codec".parse()?, None, CanvasScene::blank()?)?;
        let saved = image.insert(&store, &blank, None, None, Some(16.0.try_into()?))?;
        let doc = &saved.document;
        let key = doc.selected().unwrap().file_id.as_ref().unwrap();
        assert_eq!(doc.scene().asset(key).unwrap().mime_type(), Some(mime));
        let raw = store.assets().raster(image.digest(), false, 16)?;
        let first = &raw.pixels.bytes()[..4];
        assert!(
            first.iter().zip(FIRST).all(|(&a, b)| a.abs_diff(b) < 4),
            "{ext} {first:?}"
        );

        // A different library must be able to reconstruct the exact original
        // after transfer without access to the source or this preview cache.
        let other = CanvasStore::new(temp.path().join("other"));
        let json = doc.scene().excalidraw_json(&store.assets())?;
        let portable = CanvasScene::import_excalidraw(&json, &other.assets())?;
        assert_eq!(other.assets().read(image.digest())?, bytes);
        assert!(CanvasDocument::open(portable)?.same_content(doc));
        let out = temp.path().join("export.canvas");
        CancellationToken::new().with_scope(|scope| {
            store.export(
                &saved,
                &out,
                CanvasExportOptions {
                    allow_lossy: true,
                    ..Default::default()
                },
                &scope,
            )
        })?;
        let model: JsonCanvas = facet_json::from_str(&fs::read_to_string(&out)?)?;
        let file = temp.path().join(model.nodes[0].file.as_ref().unwrap());
        assert_eq!(file.extension().unwrap(), mime.extension());
        assert_eq!(fs::read(file)?, bytes);

        for extension in ["png", "svg"] {
            let out = out.with_extension(extension);
            CancellationToken::new().with_scope(|scope| {
                store.export(
                    &saved,
                    &out,
                    CanvasExportOptions {
                        embed_scene: true,
                        ..Default::default()
                    },
                    &scope,
                )
            })?;
            let flattened = if extension == "png" {
                fs::read(&out)?
            } else {
                let text = fs::read_to_string(&out)?;
                let src = text.split_once("xlink:href=\"data:").unwrap().1;
                let safe = if format == ImageFormat::Jpeg {
                    "image/jpeg"
                } else {
                    "image/png"
                };
                assert!(src.starts_with(safe), "{ext}");
                STANDARD.decode(
                    src.split_once(";base64,")
                        .unwrap()
                        .1
                        .split('"')
                        .next()
                        .unwrap(),
                )?
            };
            let still = CanvasRaster::decode(&flattened)?.0;
            let [w, h] = still.size();
            let center = ((h / 2 * w + w / 2) * 4) as usize;
            assert_eq!(
                &still.bytes()[center..center + 4],
                first,
                "{ext} -> {extension}"
            );
            let destination = CanvasStore::new(temp.path().join(format!("import-{extension}")));
            let imported = destination.import(&out)?;
            assert!(imported.document.same_content(doc));
            assert_eq!(destination.assets().read(image.digest())?, bytes);
        }
        assert_eq!(fs::read(&path)?, bytes);
    }
    Ok(())
}

#[test]
fn aliases_preserve_imported_metadata_and_extension_hints_cannot_override_the_decoder() -> Result<()>
{
    let temp = tempfile::tempdir()?;
    let assets = CanvasStore::new(temp.path().to_owned()).assets();
    let bytes = source(ImageFormat::Jpeg)?;
    let path = temp.path().join("renamed.gif");
    fs::write(&path, &bytes)?;
    let image = CanvasImage::read(&assets, &path)?;
    let doc = image.place(
        &CanvasDocument::open(CanvasScene::blank()?)?,
        [0.; 2],
        Some(16.0.try_into()?),
    )?;
    let json = doc
        .scene()
        .excalidraw_json(&assets)?
        .replace("image/jpeg", "image/jfif");
    let scene = CanvasScene::import_excalidraw(&json, &assets)?;
    let file = doc.selected().unwrap().file_id.as_ref().unwrap();
    assert_eq!(
        scene.asset(file).unwrap().mime_type(),
        Some(CanvasImageMime::Jpeg)
    );
    assert!(
        scene
            .excalidraw_json(&assets)?
            .contains("data:image/jfif;base64,")
    );
    assert!(!CanvasImageMime::raster_path(Path::new(
        "board.excalidraw.svg"
    )));
    assert!(!CanvasImageMime::raster_path(Path::new("file.avif")));
    fs::write(&path, b"not an image")?;
    let error = CanvasImage::read(&assets, &path).unwrap_err();
    assert!(format!("{error:#}").contains("Unrecognized canvas image"));
    Ok(())
}
