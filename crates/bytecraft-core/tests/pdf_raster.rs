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
