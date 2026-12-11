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
    engine.crop_pages(
        &merged,
        CropMargins {
            left: 20.,
            top: 40.,
            right: 0.,
            bottom: 0.,
        },
        Some(&[2..=2]),
        &cropped,
        || false,
    )?;
    let rotated = dir.join("rotated.pdf");
    engine.rotate_pages(
        &cropped,
        ClockwiseRotation::Quarter,
        Some(&[2..=2]),
        &rotated,
        || false,
    )?;
    let original = fs::read(&rotated)?;
    let destination = dir.join("selected-jpg");
    let options = || RasterExport {
        ranges: Some(&[2..=2]),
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
