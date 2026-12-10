mod common;

use bytecraft_core::pdf::{PdfError, Qpdf};
use std::{fs, path::PathBuf, process::Command, time::Duration};

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn extracts_requested_pages_and_rejects_invalid_ranges() -> Result<(), Box<dyn std::error::Error>> {
    let executable = PathBuf::from(std::env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF"));
    let qpdf = Qpdf::new(&executable, Duration::from_secs(10))?;
    let directory = tempfile::tempdir()?;
    let first = directory.path().join("first.pdf");
    let second = directory.path().join("second.pdf");
    common::write_pdf(&first, "first page marker")?;
    common::write_pdf(&second, "second page marker")?;
    let source = directory.path().join("source.pdf");
    qpdf.merge(&[first, second], &source, || false)?;
    let source_bytes = fs::read(&source)?;

    let destination = directory.path().join("extracted.pdf");
    let result = qpdf.extract_pages(
        &source,
        std::slice::from_ref(&(2..=2)),
        &destination,
        || false,
    )?;
    assert_eq!(result.pages, 1);
    assert_eq!(fs::read(&source)?, source_bytes);

    let inspection = directory.path().join("inspection.qdf");
    let status = Command::new(&executable)
        .args(["--qdf", "--stream-data=uncompress"])
        .args([&destination, &inspection])
        .status()?;
    assert!(status.success());
    let bytes = fs::read(inspection)?;
    let contents = String::from_utf8_lossy(&bytes);
    assert!(contents.contains("second page marker"));
    assert!(!contents.contains("first page marker"));

    let invalid = directory.path().join("invalid.pdf");
    for ranges in [
        &[][..],
        std::slice::from_ref(&(0..=1)),
        std::slice::from_ref(&(1..=3)),
    ] {
        assert!(matches!(
            qpdf.extract_pages(&source, ranges, &invalid, || false),
            Err(PdfError::InvalidInput(_))
        ));
        assert!(!invalid.exists());
    }

    let reordered = directory.path().join("reordered.pdf");
    assert_eq!(
        qpdf.extract_pages(&source, &[2..=2, 1..=1], &reordered, || false)?
            .pages,
        2
    );
    Ok(())
}
