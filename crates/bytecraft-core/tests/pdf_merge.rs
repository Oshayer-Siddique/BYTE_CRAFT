mod common;

use bytecraft_core::pdf::{PdfError, Qpdf};
use std::{fs, path::PathBuf, process::Command, time::Duration};

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn merges_real_pdfs_in_order_and_preserves_the_sources() -> Result<(), Box<dyn std::error::Error>> {
    let executable = PathBuf::from(std::env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF"));
    let qpdf = Qpdf::new(&executable, Duration::from_secs(10))?;
    let directory = tempfile::tempdir()?;
    let first = directory.path().join("@résumé first.pdf");
    let second = directory.path().join("second.pdf");
    let destination = directory.path().join("merged.pdf");
    common::write_pdf(&first, "first page marker")?;
    common::write_pdf(&second, "second page marker")?;
    let first_bytes = fs::read(&first)?;
    let second_bytes = fs::read(&second)?;

    let merged = qpdf.merge(&[second.clone(), first.clone()], &destination, || false)?;
    assert_eq!(merged.pages, 2);
    assert_eq!(fs::read(&first)?, first_bytes);
    assert_eq!(fs::read(&second)?, second_bytes);

    let inspection = directory.path().join("inspection.qdf");
    let status = Command::new(&executable)
        .args(["--qdf", "--stream-data=uncompress"])
        .args([&destination, &inspection])
        .status()?;
    assert!(status.success());
    let bytes = String::from_utf8_lossy(&fs::read(inspection)?).into_owned();
    assert!(bytes.find("second page marker").unwrap() < bytes.find("first page marker").unwrap());

    let bad = directory.path().join("invalid.pdf");
    fs::write(&bad, b"invalid PDF")?;
    let failed = directory.path().join("failed.pdf");
    assert!(matches!(
        qpdf.merge(&[first.clone(), bad], &failed, || false),
        Err(PdfError::InputFailed { input: 2, .. })
    ));
    assert!(!failed.exists());

    assert!(matches!(
        qpdf.merge(&[first.clone(), second], &failed, || true),
        Err(PdfError::Cancelled)
    ));
    assert!(!failed.exists());

    let before = fs::read(&destination)?;
    let error = qpdf
        .merge(&[first.clone(), first], &destination, || false)
        .unwrap_err();
    assert!(
        matches!(error, PdfError::Io(error) if error.kind() == std::io::ErrorKind::AlreadyExists)
    );
    assert_eq!(fs::read(destination)?, before);
    Ok(())
}
