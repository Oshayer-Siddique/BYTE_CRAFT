mod common;

use bytecraft_core::pdf::{Qpdf, RasterExport, RasterFormat, RedactionArea};
use std::{
    env, fs,
    num::NonZeroU32,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

#[test]
#[ignore = "requires QPDF and Poppler"]
fn redaction_rebuilds_the_document_without_underlying_text()
-> Result<(), Box<dyn std::error::Error>> {
    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF");
    let poppler = PathBuf::from(env::var_os("BYTECRAFT_POPPLER").expect("BYTECRAFT_POPPLER"));
    let renderer = poppler.join(format!("pdftocairo{}", env::consts::EXE_SUFFIX));
    let extractor = poppler.join(format!("pdftotext{}", env::consts::EXE_SUFFIX));
    let engine = Qpdf::new(Path::new(&qpdf), Duration::from_secs(45))?;
    let work = tempfile::tempdir()?;
    let input = work.path().join("input.pdf");
    common::write_pdf(&input, "REMOVE THIS")?;
    let original = fs::read(&input)?;
    let result = work.path().join("redacted.pdf");
    engine.redact(
        &input,
        &[RedactionArea {
            page: NonZeroU32::MIN,
            x: 0.15,
            y: 0.18,
            width: 0.7,
            height: 0.25,
        }],
        &renderer,
        &result,
        || false,
    )?;
    let text = Command::new(extractor).arg(&result).arg("-").output()?;
    assert!(text.status.success());
    assert!(String::from_utf8(text.stdout)?.trim().is_empty());
    assert!(
        !fs::read(&result)?
            .windows(b"REMOVE THIS".len())
            .any(|value| value == b"REMOVE THIS")
    );
    assert_eq!(fs::read(&input)?, original);
    let rendered = engine.render_pages(
        &result,
        RasterExport {
            ranges: None,
            dpi: 72,
            format: RasterFormat::Png { transparent: false },
        },
        &renderer,
        &work.path().join("images"),
        || false,
    )?;
    let page = image::open(rendered.directory.join("page-0001.png"))?.to_rgb8();
    assert_eq!(page.get_pixel(100, 60).0, [0; 3]);
    assert_eq!(page.get_pixel(5, 5).0, [255; 3]);
    Ok(())
}
