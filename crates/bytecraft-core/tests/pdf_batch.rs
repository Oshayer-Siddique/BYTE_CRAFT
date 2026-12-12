mod common;

use bytecraft_core::pdf::{BatchOperation, PdfError, Qpdf};
use std::{env, fs, path::Path, time::Duration};

#[test]
#[ignore = "requires QPDF"]
fn batch_publishes_two_valid_pdfs_and_rolls_back_on_failure()
-> Result<(), Box<dyn std::error::Error>> {
    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF");
    let engine = Qpdf::new(Path::new(&qpdf), Duration::from_secs(45))?;
    let work = tempfile::tempdir()?;
    let inputs = [
        work.path().join("first.pdf"),
        work.path().join("second.pdf"),
    ];
    common::write_pdf(&inputs[0], "FIRST")?;
    common::write_pdf(&inputs[1], "SECOND")?;
    let original = fs::read(&inputs[0])?;
    let destination = work.path().join("batch");
    let result = engine.batch(&inputs, BatchOperation::Compress, &destination, || false)?;
    assert_eq!(result.files, 2);
    assert!(
        result
            .directory
            .join("01-first-output/compressed.pdf")
            .is_file()
    );
    assert!(
        result
            .directory
            .join("02-second-output/compressed.pdf")
            .is_file()
    );
    assert_eq!(fs::read(&inputs[0])?, original);
    let broken = work.path().join("broken");
    fs::write(&inputs[1], "this is not a PDF")?;
    assert!(matches!(
        engine.batch(&inputs, BatchOperation::Compress, &broken, || false),
        Err(PdfError::InputFailed { input: 2, .. })
    ));
    assert!(!broken.exists());
    assert!(matches!(
        engine.batch(&inputs, BatchOperation::Compress, &broken, || true),
        Err(PdfError::Cancelled)
    ));
    assert!(!broken.exists());
    Ok(())
}
