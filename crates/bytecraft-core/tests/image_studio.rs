use bytecraft_core::raster_image::{self, ImageJobError, RasterImageFormat};
use image::{ImageBuffer, ImageFormat, Rgba};
use std::{fs, io::Cursor};

#[test]
fn converts_and_previews_real_images_without_changing_the_source()
-> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let source = folder.path().join("transparent source.png");
    let original = ImageBuffer::from_fn(52, 39, |x, y| {
        Rgba([
            (x * 4) as u8,
            (y * 5) as u8,
            153,
            if x < 26 { 0 } else { 210 },
        ])
    });
    original.save(&source)?;
    let original_bytes = fs::read(&source)?;
    let preview = raster_image::preview(&source, || false)?;
    assert_eq!((preview.width, preview.height), (52, 39));
    assert_eq!(
        image::load_from_memory(&preview.png)?.into_rgba8(),
        original
    );
    for format in [
        RasterImageFormat::Png,
        RasterImageFormat::WebP,
        RasterImageFormat::Bmp,
        RasterImageFormat::Tiff,
        RasterImageFormat::Jpeg,
    ] {
        let target = folder
            .path()
            .join(format!("converted.{}", format.extension()));
        let result = raster_image::convert(&source, &target, format, 95, || false)?;
        assert_eq!((result.width, result.height), (52, 39));
        assert_eq!(result.output_bytes, fs::metadata(&target)?.len());
        let check = image::open(target)?.into_rgba8();
        if format == RasterImageFormat::Jpeg {
            let pixel = check.get_pixel(3, 3);
            assert!(pixel.0.iter().all(|value| *value >= 245), "{pixel:?}");
        } else {
            assert!(check == original, "{format:?} changed the image samples");
        }
    }
    assert_eq!(fs::read(&source)?, original_bytes);
    Ok(())
}

#[test]
fn preserves_sixteen_bit_png_and_never_overwrites_or_publishes_cancelled_output()
-> Result<(), Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("original.png");
    let pixels = ImageBuffer::from_pixel(4, 5, Rgba([62914_u16, 33, 29997, 45645]));
    let mut bytes = Cursor::new(Vec::new());
    pixels.write_to(&mut bytes, ImageFormat::Png)?;
    fs::write(&source, bytes.get_ref())?;
    let target = directory.path().join("16-bit.png");
    raster_image::convert(&source, &target, RasterImageFormat::Png, 90, || false)?;
    assert_eq!(image::open(&target)?.into_rgba16(), pixels);
    let published = fs::read(&target)?;
    assert!(raster_image::convert(&source, &target, RasterImageFormat::Png, 90, || false).is_err());
    assert_eq!(fs::read(target)?, published);
    let cancelled = directory.path().join("cancelled.png");
    assert!(matches!(
        raster_image::convert(&source, &cancelled, RasterImageFormat::Png, 90, || true),
        Err(ImageJobError::Cancelled)
    ));
    assert!(!cancelled.exists());
    let wrong = directory.path().join("wrong.jpg");
    assert!(raster_image::convert(&source, &wrong, RasterImageFormat::Png, 90, || false).is_err());
    assert!(!wrong.exists());
    assert_eq!(fs::read(source)?, *bytes.get_ref());
    Ok(())
}

#[test]
fn compresses_png_losslessly_and_retains_the_original_when_there_are_no_savings()
-> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::raster_image::{ImageCompression, ImageCompressionResult};
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};

    let directory = tempfile::tempdir()?;
    let source = directory.path().join("uncompressed.png");
    let original = ImageBuffer::from_pixel(240, 200, Rgba([27u8, 60, 130, 95]));
    let file = fs::File::create(&source)?;
    original.write_with_encoder(PngEncoder::new_with_quality(
        file,
        CompressionType::Uncompressed,
        FilterType::NoFilter,
    ))?;
    let original_bytes = fs::read(&source)?;
    let output = directory.path().join("optimized.png");
    let ImageCompressionResult::Saved(result) =
        raster_image::compress(&source, &output, ImageCompression::Png, || false)?
    else {
        panic!("expected a smaller PNG")
    };
    assert!(result.output_bytes < result.input_bytes);
    assert!(image::open(&output)?.into_rgba8() == original);
    let skipped = directory.path().join("already-optimized.png");
    assert!(matches!(
        raster_image::compress(&output, &skipped, ImageCompression::Png, || false)?,
        ImageCompressionResult::NoSavings { .. }
    ));
    assert!(!skipped.exists());
    let jpeg = directory.path().join("compressed.jpg");
    let ImageCompressionResult::Saved(jpeg) = raster_image::compress(
        &source,
        &jpeg,
        ImageCompression::Jpeg { quality: 78 },
        || false,
    )?
    else {
        panic!("expected a smaller JPEG")
    };
    assert_eq!((jpeg.width, jpeg.height), (240, 200));
    assert_eq!(fs::read(&source)?, original_bytes);
    Ok(())
}

#[test]
#[ignore = "requires BYTECRAFT_CWEBP to point to cwebp"]
fn compresses_image_with_lossy_webp_sidecar() -> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::raster_image::{ImageCompression, ImageCompressionResult};
    use std::{env, path::PathBuf};

    let executable = PathBuf::from(env::var_os("BYTECRAFT_CWEBP").expect("BYTECRAFT_CWEBP"));
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("image.bmp");
    let image = ImageBuffer::from_fn(180, 120, |x, y| Rgba([x as u8, y as u8, 160, 130]));
    image.save(&source)?;
    let output = directory.path().join("compressed.webp");
    let ImageCompressionResult::Saved(result) = raster_image::compress(
        &source,
        &output,
        ImageCompression::LossyWebP {
            quality: 75,
            executable: &executable,
        },
        || false,
    )?
    else {
        panic!("expected a smaller WebP")
    };
    assert!(result.output_bytes < result.input_bytes);
    let decoded = image::open(output)?.into_rgba8();
    assert_eq!(decoded.dimensions(), (180, 120));
    assert_eq!(decoded.get_pixel(30, 30).0[3], 130);
    Ok(())
}

#[test]
fn resizes_to_exact_fit_fill_and_percentage_dimensions() -> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::raster_image::{ImageSize, ResizeMode};
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("source.png");
    let pixels = ImageBuffer::from_fn(120, 60, |x, _| match x {
        0..30 => Rgba([0u8, 0, 255, 255]),
        30..90 => Rgba([255u8, 0, 0, 255]),
        _ => Rgba([0u8, 0, 255, 255]),
    });
    pixels.save(&source)?;
    let bytes = fs::read(&source)?;
    for (name, size, expected) in [
        (
            "fit",
            ImageSize::Pixels {
                width: 50,
                height: 50,
                mode: ResizeMode::Fit,
            },
            (50, 25),
        ),
        (
            "fill",
            ImageSize::Pixels {
                width: 50,
                height: 50,
                mode: ResizeMode::Fill,
            },
            (50, 50),
        ),
        (
            "exact",
            ImageSize::Pixels {
                width: 100,
                height: 25,
                mode: ResizeMode::Exact,
            },
            (100, 25),
        ),
        ("half", ImageSize::Percent(50), (60, 30)),
    ] {
        let output = directory.path().join(format!("{name}.png"));
        let result =
            raster_image::resize(&source, &output, RasterImageFormat::Png, 90, size, || false)?;
        assert_eq!((result.width, result.height), expected);
        let decoded = image::open(output)?.into_rgba8();
        assert_eq!(decoded.dimensions(), expected);
        if name == "fill" {
            assert!(
                decoded
                    .pixels()
                    .all(|color| *color == Rgba([255, 0, 0, 255]))
            );
        }
    }
    let over_limit = directory.path().join("oversize.png");
    assert!(
        raster_image::resize(
            &source,
            &over_limit,
            RasterImageFormat::Png,
            90,
            ImageSize::Pixels {
                width: 16_384,
                height: 16_384,
                mode: ResizeMode::Exact
            },
            || false
        )
        .is_err()
    );
    assert!(!over_limit.exists());
    assert_eq!(fs::read(source)?, bytes);
    Ok(())
}

#[test]
fn finds_target_size_from_verified_candidates() -> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::raster_image::{ImageTarget, TargetEncoding, TargetResult};
    use std::num::NonZeroU64;
    let folder = tempfile::tempdir()?;
    let source = folder.path().join("pattern.png");
    ImageBuffer::from_fn(320, 240, |x, y| {
        Rgba([
            (x.wrapping_mul(y) % 255) as u8,
            (x % 255) as u8,
            (y % 255) as u8,
            255,
        ])
    })
    .save(&source)?;
    let target = folder.path().join("target.jpg");
    let settings = ImageTarget {
        bytes: NonZeroU64::new(15_000).unwrap(),
        minimum_quality: 45,
        allow_resize: true,
        encoding: TargetEncoding::Jpeg,
    };
    let TargetResult::Saved {
        image,
        target: limit,
        quality,
    } = raster_image::compress_to_target(&source, &target, settings, || false)?
    else {
        panic!("expected a candidate")
    };
    assert!(image.output_bytes <= limit && quality >= 45);
    assert_eq!(image.output_bytes, fs::metadata(&target)?.len());
    let already_small = folder.path().join("already-small.jpg");
    let settings = ImageTarget {
        bytes: NonZeroU64::new(20_000).unwrap(),
        minimum_quality: 45,
        allow_resize: false,
        encoding: TargetEncoding::Jpeg,
    };
    assert!(matches!(
        raster_image::compress_to_target(&target, &already_small, settings, || false)?,
        TargetResult::Original {
            smallest_candidate: None,
            ..
        }
    ));
    assert!(!already_small.exists());
    Ok(())
}

#[test]
fn crops_the_exact_pixels_and_rejects_out_of_bounds_regions()
-> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::raster_image::CropRect;
    let folder = tempfile::tempdir()?;
    let source = folder.path().join("crop-source.png");
    let input = ImageBuffer::from_fn(30, 20, |x, y| Rgba([x as u8, y as u8, 55, 255]));
    input.save(&source)?;
    let output = folder.path().join("crop.png");
    let rect = CropRect {
        x: 7,
        y: 4,
        width: 10,
        height: 8,
    };
    raster_image::crop(&source, &output, RasterImageFormat::Png, rect, || false)?;
    let result = image::open(output)?.into_rgba8();
    assert_eq!(result.dimensions(), (10, 8));
    assert_eq!(result.get_pixel(0, 0), input.get_pixel(7, 4));
    assert_eq!(result.get_pixel(9, 7), input.get_pixel(16, 11));
    let invalid = folder.path().join("out-of-bounds.png");
    assert!(
        raster_image::crop(
            &source,
            &invalid,
            RasterImageFormat::Png,
            CropRect {
                x: u32::MAX,
                ..rect
            },
            || false
        )
        .is_err()
    );
    assert!(!invalid.exists());
    Ok(())
}

#[test]
fn rotates_and_flips_pixels_in_screen_order() -> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::raster_image::{OrientationEdit, Rotation};
    let folder = tempfile::tempdir()?;
    let source = folder.path().join("original.png");
    let pixels = ImageBuffer::from_fn(3, 2, |x, y| Rgba([x as u8, y as u8, 50, 255]));
    pixels.save(&source)?;
    let output = folder.path().join("rotated.png");
    raster_image::rotate_flip(
        &source,
        &output,
        RasterImageFormat::Png,
        OrientationEdit {
            rotation: Rotation::Quarter,
            horizontal: true,
            vertical: false,
        },
        || false,
    )?;
    let decoded = image::open(output)?.into_rgba8();
    assert_eq!(decoded.dimensions(), (2, 3));
    for (x, y, pixel) in pixels.enumerate_pixels() {
        assert_eq!(decoded.get_pixel(y, x), pixel);
    }
    Ok(())
}

#[test]
fn watermarks_with_a_logo_and_preserves_the_original() -> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::raster_image::{ImageWatermark, WatermarkContent};
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("image.png");
    ImageBuffer::from_pixel(100, 60, Rgba([0u8, 0, 255, 255])).save(&source)?;
    let original = fs::read(&source)?;
    let mut stamp = Cursor::new(Vec::new());
    ImageBuffer::from_pixel(20, 20, Rgba([255u8, 0, 0, 255]))
        .write_to(&mut stamp, ImageFormat::Png)?;
    let output = directory.path().join("marked.png");
    raster_image::watermark(
        &source,
        &output,
        RasterImageFormat::Png,
        ImageWatermark {
            content: WatermarkContent::Logo(stamp.get_ref()),
            x_percent: 50.,
            y_percent: 50.,
            width_percent: 20.,
            opacity: 50,
        },
        || false,
    )?;
    let image = image::open(output)?.into_rgba8();
    assert_eq!(image.get_pixel(0, 0).0, [0, 0, 255, 255]);
    let [red, _, blue, alpha] = image.get_pixel(50, 30).0;
    assert!((125..=130).contains(&red) && (125..=130).contains(&blue) && alpha == 255);
    assert_eq!(fs::read(source)?, original);
    Ok(())
}

#[test]
#[ignore = "requires BYTECRAFT_CHROMIUM"]
fn renders_text_watermark_locally() -> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::raster_image::{ImageWatermark, WatermarkContent};
    let chromium = std::path::PathBuf::from(
        std::env::var_os("BYTECRAFT_CHROMIUM").expect("BYTECRAFT_CHROMIUM"),
    );
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("image.png");
    ImageBuffer::from_pixel(250, 160, Rgba([0u8, 0, 255, 255])).save(&source)?;
    let output = directory.path().join("marked.png");
    raster_image::watermark(
        &source,
        &output,
        RasterImageFormat::Png,
        ImageWatermark {
            content: WatermarkContent::Text {
                text: "Draft & review",
                color: [255, 255, 255],
                browser: &chromium,
            },
            x_percent: 50.,
            y_percent: 50.,
            width_percent: 80.,
            opacity: 80,
        },
        || false,
    )?;
    let image = image::open(output)?.into_rgba8();
    assert!(image.pixels().any(|pixel| pixel.0[0] > 100));
    assert_eq!(image.get_pixel(0, 0).0, [0, 0, 255, 255]);
    Ok(())
}

#[test]
fn strips_exif_from_a_png_copy_with_displayed_orientation() -> Result<(), Box<dyn std::error::Error>>
{
    use image::{ImageEncoder, codecs::jpeg::JpegEncoder};
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("oriented.jpg");
    let mut encoder = JpegEncoder::new_with_quality(fs::File::create(&source)?, 95);
    encoder.set_exif_metadata(vec![
        b'I', b'I', 42, 0, 8, 0, 0, 0, 2, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0x25, 0x88,
        4, 0, 1, 0, 0, 0, 38, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ])?;
    image::RgbImage::from_pixel(40, 25, image::Rgb([20, 40, 60])).write_with_encoder(encoder)?;
    let original = fs::read(&source)?;
    let metadata = raster_image::inspect_metadata(&source, || false)?;
    assert!(metadata.gps && metadata.exif);
    assert_eq!(metadata.orientation, 6);
    let output = dir.path().join("clean.png");
    let result = raster_image::clean_metadata(&source, &output, || false)?;
    assert_eq!((result.width, result.height), (25, 40));
    let metadata = raster_image::inspect_metadata(&output, || false)?;
    assert!(!metadata.gps && !metadata.exif);
    assert_eq!(metadata.orientation, 1);
    assert_eq!(fs::read(source)?, original);
    Ok(())
}

#[test]
#[ignore = "requires BYTECRAFT_CHROMIUM"]
fn renders_svg_without_running_scripts_or_fetching_resources()
-> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::raster_image::SvgConversion;
    use std::net::TcpListener;
    let chromium = std::path::PathBuf::from(
        std::env::var_os("BYTECRAFT_CHROMIUM").expect("BYTECRAFT_CHROMIUM"),
    );
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("source.svg");
    fs::write(
        &source,
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" onload="document.getElementById('art').setAttribute('fill','red')" width="80" height="40">
      <rect id="art" x="8" y="8" width="64" height="24" fill="blue"/>
      <image href="http://{}/asset.png" width="80" height="40"/></svg>"#,
            listener.local_addr()?
        ),
    )?;
    let preview = raster_image::preview_svg(&source, &chromium, || false)?;
    assert_eq!((preview.width, preview.height), (80, 40));
    let converted = directory.path().join("output.png");
    raster_image::convert_svg(
        &source,
        &converted,
        SvgConversion {
            browser: &chromium,
            format: RasterImageFormat::Png,
            size: Some((160, 80)),
            quality: 95,
        },
        || false,
    )?;
    let image = image::open(converted)?.into_rgba8();
    assert_eq!(image.dimensions(), (160, 80));
    assert_eq!(image.get_pixel(80, 40).0, [0, 0, 255, 255]);
    assert_eq!(image.get_pixel(1, 1).0[3], 0);
    assert!(
        matches!(listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
    Ok(())
}

#[test]
fn creates_timed_gif_and_extracts_frames_atomically() -> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::raster_image::GifLoop;
    use image::{AnimationDecoder, codecs::gif::GifDecoder};
    let dir = tempfile::tempdir()?;
    let paths = [dir.path().join("red.png"), dir.path().join("green.png")];
    ImageBuffer::from_pixel(20, 15, Rgba([255u8, 0, 0, 255])).save(&paths[0])?;
    ImageBuffer::from_pixel(20, 15, Rgba([0u8, 255, 0, 255])).save(&paths[1])?;
    let output = dir.path().join("timed.gif");
    raster_image::create_gif(&paths, &output, 170, GifLoop::Forever, || false)?;
    let mut frames = GifDecoder::new(Cursor::new(fs::read(&output)?))?.into_frames();
    let first = frames.next().unwrap()?;
    let delay = first.delay().numer_denom_ms();
    assert_eq!(delay.0, delay.1 * 170);
    let folder = dir.path().join("frames");
    let result = raster_image::extract_gif_frames(&output, &folder, || false)?;
    assert_eq!((result.frames, result.width, result.height), (2, 20, 15));
    assert_eq!(
        image::open(folder.join("frame-001.png"))?
            .into_rgba8()
            .get_pixel(4, 4)
            .0,
        [255, 0, 0, 255]
    );
    assert_eq!(
        image::open(folder.join("frame-002.png"))?
            .into_rgba8()
            .get_pixel(4, 4)
            .0,
        [0, 255, 0, 255]
    );
    let cancelled = dir.path().join("cancelled");
    assert!(matches!(
        raster_image::extract_gif_frames(&output, &cancelled, || true),
        Err(ImageJobError::Cancelled)
    ));
    assert!(!cancelled.exists());
    Ok(())
}
