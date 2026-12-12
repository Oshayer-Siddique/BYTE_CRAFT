mod common;

use bytecraft_core::pdf::{
    ImageLayout, ImagePageOptions, OcrEngines, OcrLanguage, OcrOptions, Qpdf, RasterExport,
    RasterFormat,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::Duration,
};

#[test]
#[ignore = "requires QPDF, Poppler and Tesseract with English data"]
fn adds_searchable_text_without_replacing_the_scan() -> Result<(), Box<dyn std::error::Error>> {
    let qpdf = PathBuf::from(env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF"));
    let poppler = PathBuf::from(env::var_os("BYTECRAFT_POPPLER").expect("BYTECRAFT_POPPLER"));
    let tesseract = PathBuf::from(env::var_os("BYTECRAFT_TESSERACT").expect("BYTECRAFT_TESSERACT"));
    let suffix = env::consts::EXE_SUFFIX;
    let renderer = poppler.join(format!("pdftocairo{suffix}"));
    let extractor = poppler.join(format!("pdftotext{suffix}"));
    let engine = Qpdf::new(&qpdf, Duration::from_secs(60))?;
    let work = tempfile::tempdir()?;
    let source = work.path().join("source.pdf");
    common::write_pdf(&source, "SCAN SAMPLE")?;
    let rendered = engine.render_pages(
        &source,
        RasterExport {
            ranges: None,
            dpi: 300,
            format: RasterFormat::Png { transparent: false },
        },
        &renderer,
        &work.path().join("raster"),
        || false,
    )?;
    let scan = work.path().join("scan.pdf");
    engine.images_to_pdf(
        &[rendered.directory.join("page-0001.png")],
        ImagePageOptions {
            width_points: 200.,
            height_points: 200.,
            margin_points: 0.,
            layout: ImageLayout::Fit,
        },
        &scan,
        || false,
    )?;
    let bytes = fs::read(&scan)?;
    let result = work.path().join("searchable.pdf");
    engine.searchable_pdf(
        &scan,
        OcrOptions {
            ranges: None,
            dpi: 300,
            language: OcrLanguage::English,
        },
        OcrEngines {
            renderer: &renderer,
            extractor: &extractor,
            tesseract: &tesseract,
        },
        &result,
        || false,
    )?;
    let text = work.path().join("recognized.txt");
    engine.export_text(&result, false, &extractor, &text, || false)?;
    let recognized = fs::read_to_string(text)?;
    assert!(
        recognized.split_whitespace().collect::<Vec<_>>() == ["SCAN", "SAMPLE"],
        "{recognized:?}"
    );
    assert_eq!(fs::read(&scan)?, bytes);
    let render = |path: &Path, name: &str| {
        engine.render_pages(
            path,
            RasterExport {
                ranges: None,
                dpi: 144,
                format: RasterFormat::Png { transparent: false },
            },
            &renderer,
            &work.path().join(name),
            || false,
        )
    };
    let original = image::open(render(&scan, "before")?.directory.join("page-0001.png"))?.to_rgb8();
    let output = image::open(render(&result, "after")?.directory.join("page-0001.png"))?.to_rgb8();
    assert_eq!(original, output);
    Ok(())
}

#[test]
#[ignore = "requires QPDF, Poppler and Tesseract with English and Bangla data"]
fn recognizes_bangla_in_local_scan() -> Result<(), Box<dyn std::error::Error>> {
    let qpdf = PathBuf::from(env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF"));
    let poppler = PathBuf::from(env::var_os("BYTECRAFT_POPPLER").expect("BYTECRAFT_POPPLER"));
    let tesseract = PathBuf::from(env::var_os("BYTECRAFT_TESSERACT").expect("BYTECRAFT_TESSERACT"));
    let renderer = poppler.join(format!("pdftocairo{}", env::consts::EXE_SUFFIX));
    let extractor = poppler.join(format!("pdftotext{}", env::consts::EXE_SUFFIX));
    let engine = Qpdf::new(&qpdf, Duration::from_secs(60))?;
    let work = tempfile::tempdir()?;
    let image = work.path().join("bangla.png");
    fs::write(&image, include_bytes!("fixtures/bangla-scan.png"))?;
    let scan = work.path().join("bangla.pdf");
    engine.images_to_pdf(
        &[image],
        ImagePageOptions {
            width_points: 480.,
            height_points: 237.5,
            margin_points: 0.,
            layout: ImageLayout::Fit,
        },
        &scan,
        || false,
    )?;
    for (name, language) in [
        ("bangla", OcrLanguage::Bangla),
        ("combined", OcrLanguage::EnglishBangla),
    ] {
        let result = work.path().join(format!("searchable-{name}.pdf"));
        engine.searchable_pdf(
            &scan,
            OcrOptions {
                ranges: None,
                dpi: 200,
                language,
            },
            OcrEngines {
                renderer: &renderer,
                extractor: &extractor,
                tesseract: &tesseract,
            },
            &result,
            || false,
        )?;
        let text = work.path().join(format!("{name}.txt"));
        engine.export_text(&result, false, &extractor, &text, || false)?;
        let recognized = fs::read_to_string(text)?;
        assert!(
            recognized.split_whitespace().any(|word| word == "বাংলা"),
            "{recognized:?}"
        );
    }
    Ok(())
}
