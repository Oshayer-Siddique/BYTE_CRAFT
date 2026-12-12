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
