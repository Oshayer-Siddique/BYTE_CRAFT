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
