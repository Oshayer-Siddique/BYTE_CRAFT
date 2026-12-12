mod common;

use bytecraft_core::pdf::{BatchOperation, PdfError, Qpdf, RasterExport, RasterFormat};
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
    let mut updates = Vec::new();
    let result = engine.batch_with_progress(
        &inputs,
        BatchOperation::Compress,
        &destination,
        || false,
        |completed, item| {
            assert!(!destination.exists());
            updates.push((completed, item.map(Path::to_path_buf)));
        },
    )?;
    assert_eq!(
        updates,
        vec![
            (0, Some(inputs[0].clone())),
            (1, Some(inputs[1].clone())),
            (2, None)
        ]
    );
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

#[test]
#[ignore = "requires QPDF, Chromium and Poppler"]
fn batch_watermarks_and_exports_both_pdfs() -> Result<(), Box<dyn std::error::Error>> {
    use std::path::PathBuf;

    let qpdf = PathBuf::from(env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF"));
    let browser = PathBuf::from(env::var_os("BYTECRAFT_CHROMIUM").expect("BYTECRAFT_CHROMIUM"));
    let poppler = PathBuf::from(env::var_os("BYTECRAFT_POPPLER").expect("BYTECRAFT_POPPLER"));
    let renderer = poppler.join(format!("pdftocairo{}", env::consts::EXE_SUFFIX));
    let engine = Qpdf::new(&qpdf, Duration::from_secs(45))?;
    let work = tempfile::tempdir()?;
    let inputs = [work.path().join("alpha.pdf"), work.path().join("beta.pdf")];
    common::write_pdf(&inputs[0], "ALPHA")?;
    common::write_pdf(&inputs[1], "BETA")?;
    let marked = engine.batch(
        &inputs,
        BatchOperation::Watermark {
            text: "DRAFT",
            browser: &browser,
        },
        &work.path().join("marked"),
        || false,
    )?;
    assert_eq!(marked.files, 2);
    let png = engine.batch(
        &inputs,
        BatchOperation::ExportPng {
            dpi: 72,
            renderer: &renderer,
        },
        &work.path().join("png"),
        || false,
    )?;
    assert_eq!(png.files, 2);
    for (index, name) in ["alpha", "beta"].iter().enumerate() {
        let folder = format!("{:02}-{name}-output", index + 1);
        let image = image::open(png.directory.join(&folder).join("page-0001.png"))?.into_rgb8();
        assert_eq!((image.width(), image.height()), (200, 200));
        let pdf = marked.directory.join(&folder).join("watermarked.pdf");
        let clean = work.path().join(format!("{name}-clean.pdf"));
        engine.remove_watermarks(&pdf, &clean, || false)?;
        let render = |source: &Path, suffix: &str| -> Result<_, Box<dyn std::error::Error>> {
            let rendered = engine.render_pages(
                source,
                RasterExport {
                    ranges: None,
                    dpi: 72,
                    format: RasterFormat::Png { transparent: false },
                },
                &renderer,
                &work.path().join(format!("{name}-{suffix}")),
                || false,
            )?;
            Ok(image::open(rendered.directory.join("page-0001.png"))?.into_rgb8())
        };
        assert_ne!(image, render(&pdf, "marked")?);
        assert_eq!(image, render(&clean, "clean")?);
    }
    Ok(())
}
