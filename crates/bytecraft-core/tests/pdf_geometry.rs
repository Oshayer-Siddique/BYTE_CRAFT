mod common;

use bytecraft_core::pdf::{ClockwiseRotation, CropMargins, PdfError, Qpdf};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command, time::Duration};

#[test]
#[ignore = "run with BYTECRAFT_QPDF set to a real QPDF executable"]
fn crops_selected_rotated_pages_without_changing_content() -> Result<(), Box<dyn std::error::Error>>
{
    let executable = PathBuf::from(std::env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF"));
    let engine = Qpdf::new(&executable, Duration::from_secs(30))?;
    let work = tempfile::tempdir()?;
    let first = work.path().join("first.pdf");
    let second = work.path().join("second.pdf");
    common::write_pdf(&first, "First page marker")?;
    common::write_pdf(&second, "Second page marker")?;
    let merged = work.path().join("merged.pdf");
    engine.merge(&[first, second], &merged, || false)?;
    let rotated = work.path().join("rotated.pdf");
    let page_two = 2..=2;
    let selected = std::slice::from_ref(&page_two);
    engine.rotate_pages(
        &merged,
        ClockwiseRotation::Quarter,
        Some(selected),
        &rotated,
        || false,
    )?;
    let original = fs::read(&rotated)?;
    let cropped = work.path().join("cropped.pdf");
    let margins = CropMargins {
        left: 10.0,
        top: 20.0,
        right: 30.0,
        bottom: 40.0,
    };
    let result = engine.crop_pages(&rotated, margins, Some(selected), &cropped, || false)?;
    assert_eq!(result.pages, 2);
    assert_eq!(fs::read(&rotated)?, original);
    let data = Command::new(&executable)
        .args([
            "--json=2",
            "--json-key=pages",
            "--json-key=qpdf",
            "--json-stream-data=inline",
            "--decode-level=generalized",
        ])
        .arg(&cropped)
        .output()?;
    assert!(
        data.status.success(),
        "{}",
        String::from_utf8_lossy(&data.stderr)
    );
    let saved: Value = serde_json::from_slice(&data.stdout)?;
    let page = |index: usize| {
        let id = saved["pages"][index]["object"].as_str().unwrap();
        &saved["qpdf"][1][format!("obj:{id}")]["value"]
    };
    assert!(page(0).get("/CropBox").is_none());
    assert_eq!(page(1)["/Rotate"], 90);
    assert_eq!(page(1)["/CropBox"], json!([20.0, 10.0, 160.0, 170.0]));
    let inspect = Command::new(&executable)
        .args(["--qdf", "--stream-data=uncompress"])
        .arg(&cropped)
        .arg("-")
        .output()?;
    assert!(inspect.status.success());
    let contents = String::from_utf8_lossy(&inspect.stdout);
    assert!(contents.contains("First page marker") && contents.contains("Second page marker"));
    let invalid = work.path().join("invalid.pdf");
    let too_large = CropMargins {
        left: 200.0,
        ..margins
    };
    assert!(matches!(
        engine.crop_pages(&rotated, too_large, None, &invalid, || false),
        Err(PdfError::InvalidInput(_))
    ));
    assert!(matches!(
        engine.crop_pages(&rotated, margins, None, &invalid, || true),
        Err(PdfError::Cancelled)
    ));
    assert!(!invalid.exists());
    Ok(())
}
