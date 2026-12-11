mod common;

use bytecraft_core::pdf::{
    ClockwiseRotation, CropMargins, OverlayFont, PageFinishing, Qpdf, TextOverlay,
    WatermarkPlacement,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

fn extract_page(pdf: &Path, page: u32) -> Result<String, Box<dyn std::error::Error>> {
    let poppler = PathBuf::from(env::var_os("BYTECRAFT_POPPLER").expect("BYTECRAFT_POPPLER"));
    let output = Command::new(poppler.join(format!("pdftotext{}", env::consts::EXE_SUFFIX)))
        .args(["-f", &page.to_string(), "-l", &page.to_string()])
        .arg(pdf)
        .arg("-")
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}

#[test]
#[ignore = "requires QPDF, Chromium and Poppler"]
fn applies_text_watermark_only_to_selected_pages() -> Result<(), Box<dyn std::error::Error>> {
    let qpdf = PathBuf::from(env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF"));
    let browser = PathBuf::from(env::var_os("BYTECRAFT_CHROMIUM").expect("BYTECRAFT_CHROMIUM"));
    let engine = Qpdf::new(&qpdf, Duration::from_secs(45))?;
    let work = tempfile::tempdir()?;
    let a = work.path().join("one.pdf");
    let b = work.path().join("two.pdf");
    let c = work.path().join("three.pdf");
    common::write_pdf(&a, "Original one")?;
    common::write_pdf(&b, "Original two")?;
    common::write_pdf(&c, "Original three")?;
    let merged = work.path().join("merged.pdf");
    engine.merge(&[a, b, c], &merged, || false)?;
    let ranges = std::slice::from_ref(&(2..=2));
    let cropped = work.path().join("cropped.pdf");
    engine.crop_pages(
        &merged,
        CropMargins {
            left: 12.0,
            top: 5.0,
            right: 3.0,
            bottom: 10.0,
        },
        Some(ranges),
        &cropped,
        || false,
    )?;
    let input = work.path().join("input.pdf");
    engine.rotate_pages(
        &cropped,
        ClockwiseRotation::Quarter,
        Some(ranges),
        &input,
        || false,
    )?;
    let original = fs::read(&input)?;
    let result = work.path().join("watermarked.pdf");
    let ranges = [1..=2, 2..=2];
    let outcome = engine.finish_pages(
        &input,
        Some(&ranges),
        PageFinishing::TextWatermark {
            text: TextOverlay {
                text: "Review Copy",
                font: OverlayFont::Sans,
                size_points: 18.0,
                color: [60, 30, 90],
            },
            placement: WatermarkPlacement {
                x: 0.5,
                y: 0.6,
                opacity: 0.4,
                degrees: 0.0,
            },
        },
        &browser,
        &result,
        || false,
    )?;
    assert_eq!(outcome.pages, 3);
    for (page, original) in [
        (1, "Original one"),
        (2, "Original two"),
        (3, "Original three"),
    ] {
        let text = extract_page(&result, page)?;
        assert!(text.contains(original), "{page}: {text:?}");
        assert_eq!(
            text.matches("Review Copy").count(),
            usize::from(page < 3),
            "{page}: {text:?}"
        );
    }
    assert_eq!(fs::read(input)?, original);
    Ok(())
}
