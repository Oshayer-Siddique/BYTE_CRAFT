mod common;

use bytecraft_core::pdf::{
    ClockwiseRotation, CropMargins, PdfError, Qpdf, RasterExport, RasterFormat,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::Duration,
};

fn poppler(name: &str) -> PathBuf {
    PathBuf::from(env::var_os("BYTECRAFT_POPPLER").expect("set BYTECRAFT_POPPLER"))
        .join(format!("{name}{}", env::consts::EXE_SUFFIX))
}

#[test]
#[ignore = "requires QPDF and Poppler"]
fn exports_selected_cropped_and_rotated_pages_at_requested_dpi()
-> Result<(), Box<dyn std::error::Error>> {
    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF");
    let engine = Qpdf::new(Path::new(&qpdf), Duration::from_secs(35))?;
    let renderer = poppler("pdftocairo");
    let work = tempfile::tempdir()?;
    let dir = work.path();
    let first = dir.join("first.pdf");
    let second = dir.join("second.pdf");
    common::write_pdf(&first, "First source page")?;
    common::write_pdf(&second, "Second source page")?;
    let merged = dir.join("merged.pdf");
    engine.merge(&[first, second], &merged, || false)?;
    let cropped = dir.join("cropped.pdf");
    let selected = std::slice::from_ref(&(2..=2));
    engine.crop_pages(
        &merged,
        CropMargins {
            left: 20.,
            top: 40.,
            right: 0.,
            bottom: 0.,
        },
        Some(selected),
        &cropped,
        || false,
    )?;
    let rotated = dir.join("rotated.pdf");
    engine.rotate_pages(
        &cropped,
        ClockwiseRotation::Quarter,
        Some(selected),
        &rotated,
        || false,
    )?;
    let original = fs::read(&rotated)?;
    let destination = dir.join("selected-jpg");
    let options = || RasterExport {
        ranges: Some(selected),
        dpi: 144,
        format: RasterFormat::Jpeg { quality: 85 },
    };
    let output = engine.render_pages(&rotated, options(), &renderer, &destination, || false)?;
    let image_path = output.directory.join("page-0002.jpg");
    assert_eq!(output.files, 1);
    assert_eq!(fs::read_dir(&output.directory)?.count(), 1);
    assert_eq!(fs::metadata(&image_path)?.len(), output.output_bytes);
    let rendered = image::open(&image_path)?.to_rgb8();
    assert_eq!(rendered.dimensions(), (320, 360));
    assert!(
        rendered
            .pixels()
            .any(|pixel| pixel.0.iter().all(|channel| *channel < 100))
    );
    assert_eq!(fs::read(&rotated)?, original);
    assert!(
        engine
            .render_pages(&rotated, options(), &renderer, &destination, || false)
            .is_err()
    );
    let cancelled = dir.join("cancelled");
    assert!(matches!(
        engine.render_pages(&rotated, options(), &renderer, &cancelled, || true),
        Err(PdfError::Cancelled)
    ));
    assert!(!cancelled.exists());
    Ok(())
}

#[test]
#[ignore = "requires QPDF and Poppler"]
fn preserves_unpainted_png_background_when_requested() -> Result<(), Box<dyn std::error::Error>> {
    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF");
    let engine = Qpdf::new(Path::new(&qpdf), Duration::from_secs(35))?;
    let work = tempfile::tempdir()?;
    let source = work.path().join("paper.pdf");
    common::write_pdf(&source, "Text on paper")?;
    for transparent in [false, true] {
        let output = engine.render_pages(
            &source,
            RasterExport {
                ranges: None,
                dpi: 144,
                format: RasterFormat::Png { transparent },
            },
            &poppler("pdftocairo"),
            &work.path().join(format!("png-{transparent}")),
            || false,
        )?;
        let png = image::open(output.directory.join("page-0001.png"))?.into_rgba8();
        assert_eq!(png.dimensions(), (400, 400));
        assert_eq!(png.get_pixel(0, 0).0[3], if transparent { 0 } else { 255 });
        assert!(png.pixels().any(|pixel| pixel[3] == 255 && pixel[0] < 40));
    }
    Ok(())
}

#[test]
#[ignore = "requires QPDF, Poppler and cwebp"]
fn encodes_lossless_and_lossy_webp_with_transparency() -> Result<(), Box<dyn std::error::Error>> {
    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF");
    let encoder = env::var_os("BYTECRAFT_CWEBP").expect("set BYTECRAFT_CWEBP");
    let engine = Qpdf::new(Path::new(&qpdf), Duration::from_secs(35))?;
    let work = tempfile::tempdir()?;
    let source = work.path().join("paper.pdf");
    common::write_pdf(&source, "Visible WebP text")?;
    let renderer = poppler("pdftocairo");
    let png = engine.render_pages(
        &source,
        RasterExport {
            ranges: None,
            dpi: 144,
            format: RasterFormat::Png { transparent: true },
        },
        &renderer,
        &work.path().join("png"),
        || false,
    )?;
    let reference = image::open(png.directory.join("page-0001.png"))?.into_rgba8();
    for lossless in [false, true] {
        let result = engine.render_pages(
            &source,
            RasterExport {
                ranges: None,
                dpi: 144,
                format: RasterFormat::Webp {
                    transparent: true,
                    lossless,
                    quality: 70,
                    encoder: encoder.clone().into(),
                },
            },
            &renderer,
            &work.path().join(format!("webp-{lossless}")),
            || false,
        )?;
        assert_eq!(fs::read_dir(&result.directory)?.count(), 1);
        let webp = image::open(result.directory.join("page-0001.webp"))?.into_rgba8();
        assert_eq!(webp.dimensions(), reference.dimensions());
        assert_eq!(webp.get_pixel(0, 0)[3], 0);
        if lossless {
            assert_eq!(reference, webp);
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires QPDF and Poppler"]
fn exports_text_with_optional_page_breaks_and_reports_image_only_input()
-> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::pdf::{ImageLayout, ImagePageOptions};
    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF");
    let engine = Qpdf::new(Path::new(&qpdf), Duration::from_secs(35))?;
    let work = tempfile::tempdir()?;
    let dir = work.path();
    let first = dir.join("first.pdf");
    let second = dir.join("second.pdf");
    common::write_pdf(&first, "First text page")?;
    common::write_pdf(&second, "Second text page")?;
    let merged = dir.join("combined.pdf");
    engine.merge(&[first, second], &merged, || false)?;
    for page_breaks in [false, true] {
        let text = dir.join(format!("with-breaks-{page_breaks}.txt"));
        let result =
            engine.export_text(&merged, page_breaks, &poppler("pdftotext"), &text, || false)?;
        let data = fs::read_to_string(result.path)?;
        assert_eq!(data.len() as u64, result.output_bytes);
        assert!(data.find("First text page").unwrap() < data.find("Second text page").unwrap());
        assert_eq!(data.contains('\u{000c}'), page_breaks);
    }
    let image = dir.join("scan.png");
    image::RgbImage::from_pixel(20, 20, image::Rgb([124, 123, 122])).save(&image)?;
    let scan = dir.join("scan.pdf");
    engine.images_to_pdf(
        &[image],
        ImagePageOptions {
            width_points: 100.,
            height_points: 100.,
            margin_points: 0.,
            layout: ImageLayout::Fit,
        },
        &scan,
        || false,
    )?;
    let blank_output = dir.join("empty.txt");
    let error = engine
        .export_text(&scan, true, &poppler("pdftotext"), &blank_output, || false)
        .unwrap_err();
    assert!(error.to_string().contains("no selectable text"));
    assert!(!blank_output.exists());
    Ok(())
}

#[test]
#[ignore = "requires QPDF and Poppler"]
fn extracts_original_jpeg_bytes_and_png_pixels() -> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::pdf::{ImageLayout, ImagePageOptions};
    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF");
    let engine = Qpdf::new(Path::new(&qpdf), Duration::from_secs(35))?;
    let work = tempfile::tempdir()?;
    let dir = work.path();
    let jpg = dir.join("photo.jpg");
    let png = dir.join("picture.png");
    let pixels =
        image::RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8 * 5, y as u8 * 4, 130]));
    pixels.save(&jpg)?;
    pixels.save(&png)?;
    let encoded = fs::read(&jpg)?;
    let pdf = dir.join("pictures.pdf");
    engine.images_to_pdf(
        &[jpg, png],
        ImagePageOptions {
            width_points: 200.,
            height_points: 200.,
            margin_points: 0.,
            layout: ImageLayout::Fit,
        },
        &pdf,
        || false,
    )?;
    let original = fs::read(&pdf)?;
    let output =
        engine.extract_images(&pdf, &poppler("pdfimages"), &dir.join("extracted"), || {
            false
        })?;
    assert_eq!(output.files, 2);
    for entry in fs::read_dir(output.directory)? {
        let file = entry?.path();
        if file.extension().unwrap() == "jpg" {
            assert_eq!(fs::read(file)?, encoded);
        } else {
            assert_eq!(image::open(file)?.to_rgb8(), pixels);
        }
    }
    assert_eq!(fs::read(&pdf)?, original);
    let text = dir.join("text.pdf");
    common::write_pdf(&text, "No image resources")?;
    let empty = dir.join("empty");
    let error = engine
        .extract_images(&text, &poppler("pdfimages"), &empty, || false)
        .unwrap_err();
    assert!(error.to_string().contains("no embedded raster images"));
    assert!(!empty.exists());
    Ok(())
}
