mod common;

use bytecraft_core::pdf::{PdfError, Qpdf};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

fn engine() -> Result<(Qpdf, PathBuf), std::io::Error> {
    let executable = PathBuf::from(std::env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF"));
    Ok((Qpdf::new(&executable, Duration::from_secs(15))?, executable))
}

fn source(engine: &Qpdf, directory: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let mut inputs = Vec::new();
    for index in 1..=4 {
        let path = directory.join(format!("page-{index}.pdf"));
        common::write_pdf(&path, &format!("page marker {index}"))?;
        inputs.push(path);
    }
    let source = directory.join("source.pdf");
    engine.merge(&inputs, &source, || false)?;
    Ok(source)
}

fn readable_pdf(qpdf: &Path, input: &Path, output: &Path) -> Result<String, std::io::Error> {
    let status = Command::new(qpdf)
        .args(["--qdf", "--stream-data=uncompress"])
        .args([input, output])
        .status()?;
    assert!(status.success());
    Ok(String::from_utf8_lossy(&fs::read(output)?).into_owned())
}

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn removes_overlapping_ranges_once_and_rejects_removing_every_page()
-> Result<(), Box<dyn std::error::Error>> {
    let (qpdf, executable) = engine()?;
    let directory = tempfile::tempdir()?;
    let source = source(&qpdf, directory.path())?;
    let original = fs::read(&source)?;
    let destination = directory.path().join("remaining.pdf");
    let result = qpdf.remove_pages(&source, &[3..=3, 2..=3], &destination, || false)?;
    assert_eq!(result.pages, 2);
    let text = readable_pdf(
        &executable,
        &destination,
        &directory.path().join("check.qdf"),
    )?;
    assert!(text.find("page marker 1").unwrap() < text.find("page marker 4").unwrap());
    assert!(!text.contains("page marker 2") && !text.contains("page marker 3"));

    let rejected = directory.path().join("rejected.pdf");
    for ranges in [
        std::slice::from_ref(&(1..=4)),
        std::slice::from_ref(&(4..=5)),
        &[][..],
    ] {
        assert!(matches!(
            qpdf.remove_pages(&source, ranges, &rejected, || false),
            Err(PdfError::InvalidInput(_))
        ));
        assert!(!rejected.exists());
    }
    assert_eq!(fs::read(source)?, original);
    Ok(())
}
