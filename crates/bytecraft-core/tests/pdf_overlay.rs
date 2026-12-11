mod common;

use bytecraft_core::pdf::{
    ClockwiseRotation, CropMargins, OverlayFont, OverlayPosition, Qpdf, TextOverlay,
};
use std::{env, fs, num::NonZeroU32, path::Path, time::Duration};

#[test]
#[ignore = "requires QPDF and Chromium"]
fn places_selectable_text_on_a_rotated_cropped_pdf() -> Result<(), Box<dyn std::error::Error>> {
    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF");
    let chromium = env::var_os("BYTECRAFT_CHROMIUM").expect("BYTECRAFT_CHROMIUM");
    let work = tempfile::tempdir()?;
    let dir = work.path();
    let engine = Qpdf::new(Path::new(&qpdf), Duration::from_secs(45))?;
    let original = dir.join("source.pdf");
    common::write_pdf(&original, "Original content")?;
    let cropped = dir.join("crop.pdf");
    engine.crop_pages(
        &original,
        CropMargins {
            left: 10.0,
            top: 20.0,
            right: 5.0,
            bottom: 12.0,
        },
        None,
        &cropped,
        || false,
    )?;
    let rotated = dir.join("rotated.pdf");
    engine.rotate_pages(&cropped, ClockwiseRotation::Quarter, None, &rotated, || {
        false
    })?;
    let original = fs::read(&rotated)?;
    let position = OverlayPosition {
        page: NonZeroU32::MIN,
        x: 0.5,
        y: 0.75,
        degrees: 0.0,
    };
    let settings = || TextOverlay {
        text: "Placed <Name> & Élodie",
        font: OverlayFont::Sans,
        size_points: 13.0,
        color: [15, 40, 80],
    };
    let destination = dir.join("placed.pdf");
    let result = engine.add_text(
        &rotated,
        position,
        settings(),
        Path::new(&chromium),
        &destination,
        || false,
    )?;
    assert_eq!(result.pages, 1);
    assert_eq!(fs::read(&rotated)?, original);
    let output = fs::read(&destination)?;
    assert!(
        engine
            .add_text(
                &rotated,
                position,
                settings(),
                Path::new(&chromium),
                &destination,
                || false
            )
            .is_err()
    );
    assert_eq!(fs::read(&destination)?, output);
    let outside = dir.join("outside.pdf");
    let invalid = OverlayPosition { x: 0.0, ..position };
    let error = engine
        .add_text(
            &rotated,
            invalid,
            settings(),
            Path::new(&chromium),
            &outside,
            || false,
        )
        .unwrap_err();
    assert!(error.to_string().contains("past the page edge"), "{error}");
    assert!(!outside.exists());

    if let Some(retain) = env::var_os("BYTECRAFT_DOCUMENT_TEST_OUTPUT") {
        let retain = Path::new(&retain);
        fs::create_dir_all(retain)?;
        fs::copy(rotated, retain.join("overlay-original.pdf"))?;
        fs::copy(destination, retain.join("overlay-text.pdf"))?;
    }
    Ok(())
}

#[test]
#[ignore = "requires QPDF and Chromium"]
fn adds_a_transparent_image_without_covering_the_page() -> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::pdf::{ImageOverlay, PdfError};
    use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;

    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF");
    let chromium = env::var_os("BYTECRAFT_CHROMIUM").expect("BYTECRAFT_CHROMIUM");
    let work = tempfile::tempdir()?;
    let dir = work.path();
    let engine = Qpdf::new(Path::new(&qpdf), Duration::from_secs(45))?;
    let source = dir.join("source.pdf");
    let first = dir.join("first.pdf");
    common::write_pdf(&first, "Untouched first page")?;
    let second = dir.join("second.pdf");
    common::write_pdf(&second, "Original content")?;
    engine.merge(&[first, second], &source, || false)?;
    let baseline = fs::read(&source)?;
    let mut image = RgbaImage::new(60, 30);
    for (x, _, pixel) in image.enumerate_pixels_mut() {
        if x < 30 {
            *pixel = Rgba([233, 21, 39, 255]);
        }
    }
    let mut png = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(image).write_to(&mut png, ImageFormat::Png)?;
    let position = OverlayPosition {
        page: NonZeroU32::new(2).unwrap(),
        x: 0.65,
        y: 0.75,
        degrees: 0.0,
    };
    let output = dir.join("with-image.pdf");
    let image = || ImageOverlay {
        bytes: png.get_ref(),
        width_fraction: 0.4,
    };
    let result = engine.add_image(
        &source,
        position,
        image(),
        Path::new(&chromium),
        &output,
        || false,
    )?;
    assert_eq!(result.pages, 2);
    assert_eq!(fs::read(&source)?, baseline);

    let signed = dir.join("signed.pdf");
    common::write_pdf_with_signature_marker(&signed, "Signed source", true)?;
    let rejected = dir.join("signed-copy.pdf");
    assert!(matches!(
        engine.add_image(
            &signed,
            position,
            image(),
            Path::new(&chromium),
            &rejected,
            || false
        ),
        Err(PdfError::SignedDocument)
    ));
    assert!(!rejected.exists());
    assert!(matches!(
        engine.add_image(
            &source,
            position,
            ImageOverlay {
                bytes: b"invalid image",
                width_fraction: 0.4
            },
            Path::new(&chromium),
            &rejected,
            || false
        ),
        Err(PdfError::InvalidInput(_))
    ));
    assert!(!rejected.exists());

    if let Some(retain) = env::var_os("BYTECRAFT_DOCUMENT_TEST_OUTPUT") {
        let retain = Path::new(&retain);
        fs::create_dir_all(retain)?;
        fs::copy(output, retain.join("overlay-image.pdf"))?;
    }
    Ok(())
}
