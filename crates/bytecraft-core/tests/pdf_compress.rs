mod common;

use bytecraft_core::pdf::{CompressionResult, PdfError, Qpdf};
use std::{fs, path::PathBuf, process::Command, time::Duration};

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn lossless_compression_preserves_page_content_and_keeps_only_smaller_output()
-> Result<(), Box<dyn std::error::Error>> {
    let executable = PathBuf::from(std::env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF"));
    let qpdf = Qpdf::new(&executable, Duration::from_secs(10))?;
    let directory = tempfile::tempdir()?;
    let input = directory.path().join("uncompressed.pdf");
    let output = directory.path().join("compressed.pdf");
    let page_text = "ByteCraft lossless fixture ".repeat(500);
    common::write_pdf(&input, &page_text)?;
    let original = fs::read(&input)?;

    let CompressionResult::Compressed {
        pdf,
        input_bytes,
        output_bytes,
    } = qpdf.compress_lossless(&input, &output, || false)?
    else {
        panic!("expected a smaller PDF");
    };
    assert_eq!(pdf.pages, 1);
    assert_eq!(input_bytes, original.len() as u64);
    assert_eq!(fs::metadata(&output)?.len(), output_bytes);
    assert!(output_bytes < input_bytes);
    assert_eq!(fs::read(&input)?, original);

    let inspect = directory.path().join("inspect.qdf");
    assert!(
        Command::new(&executable)
            .args(["--qdf", "--stream-data=uncompress"])
            .args([&output, &inspect])
            .status()?
            .success()
    );
    let inspected_bytes = fs::read(inspect)?;
    assert!(String::from_utf8_lossy(&inspected_bytes).contains(&page_text));

    let second = directory.path().join("already-optimized.pdf");
    let second_result = qpdf.compress_lossless(&output, &second, || false)?;
    assert!(matches!(second_result, CompressionResult::NoSavings { .. }));
    assert!(!second.exists());

    let signed = directory.path().join("signature-marker.pdf");
    common::write_pdf_with_signature_marker(&signed, "signature fixture", true)?;
    assert!(matches!(
        qpdf.compress_lossless(&signed, &second, || false),
        Err(PdfError::SignedDocument)
    ));
    assert!(!second.exists());
    Ok(())
}
