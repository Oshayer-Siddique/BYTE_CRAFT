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
    let marked = fs::read(&result)?;
    let clean = work.path().join("without-watermark.pdf");
    engine.remove_watermarks(&result, &clean, || false)?;
    for page in 1..=3 {
        assert_eq!(extract_page(&clean, page)?, extract_page(&input, page)?);
    }
    assert_eq!(fs::read(&result)?, marked);
    let no_op = work.path().join("no-watermark.pdf");
    assert!(engine.remove_watermarks(&clean, &no_op, || false).is_err());
    assert!(!no_op.exists());
    assert_eq!(fs::read(input)?, original);
    Ok(())
}

#[test]
#[ignore = "requires QPDF, Chromium and Poppler"]
fn image_watermark_changes_only_selected_page_pixels() -> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::pdf::ImageOverlay;
    use std::io::Cursor;
    let qpdf = PathBuf::from(env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF"));
    let browser = PathBuf::from(env::var_os("BYTECRAFT_CHROMIUM").expect("BYTECRAFT_CHROMIUM"));
    let poppler = PathBuf::from(env::var_os("BYTECRAFT_POPPLER").expect("BYTECRAFT_POPPLER"));
    let engine = Qpdf::new(&qpdf, Duration::from_secs(45))?;
    let work = tempfile::tempdir()?;
    let a = work.path().join("one.pdf");
    let b = work.path().join("two.pdf");
    common::write_pdf(&a, "Original one")?;
    common::write_pdf(&b, "Original two")?;
    let source = work.path().join("source.pdf");
    engine.merge(&[a, b], &source, || false)?;
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        20,
        10,
        image::Rgba([240, 0, 0, 255]),
    ))
    .write_to(&mut png, image::ImageFormat::Png)?;
    let target = work.path().join("result.pdf");
    engine.finish_pages(
        &source,
        Some(std::slice::from_ref(&(2..=2))),
        PageFinishing::ImageWatermark {
            image: ImageOverlay {
                bytes: png.get_ref(),
                width_fraction: 0.25,
            },
            placement: WatermarkPlacement {
                x: 0.5,
                y: 0.7,
                degrees: 0.0,
                opacity: 0.5,
            },
        },
        &browser,
        &target,
        || false,
    )?;
    for page in [1u32, 2] {
        let prefix = work.path().join(format!("render-{page}"));
        let status = Command::new(poppler.join(format!("pdftocairo{}", env::consts::EXE_SUFFIX)))
            .args([
                "-png",
                "-r",
                "72",
                "-f",
                &page.to_string(),
                "-l",
                &page.to_string(),
                "-singlefile",
            ])
            .arg(&target)
            .arg(&prefix)
            .status()?;
        assert!(status.success());
        let pixels = image::open(prefix.with_extension("png"))?.to_rgb8();
        let [r, g, b] = pixels.get_pixel(100, 140).0;
        if page == 1 {
            assert_eq!([r, g, b], [255, 255, 255]);
        } else {
            assert!(
                r > 230 && (110..=145).contains(&g) && (110..=145).contains(&b),
                "{r},{g},{b}"
            );
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires QPDF, Chromium and Poppler"]
fn numbers_discontinuous_pages_across_different_page_sizes()
-> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::pdf::{PageAlignment, PageEdge, PageNumberFormat, PageTextStyle};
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
    let wide = work.path().join("wide.pdf");
    engine.resize_pages(&c, 300.0, 180.0, None, &wide, || false)?;
    let merged = work.path().join("merged.pdf");
    engine.merge(&[a, b, wide], &merged, || false)?;
    let target = work.path().join("numbered.pdf");
    engine.finish_pages(
        &merged,
        Some(&[1..=1, 3..=3]),
        PageFinishing::PageNumbers {
            start: 9,
            format: PageNumberFormat::RomanUpper,
            prefix: "Leaf ",
            suffix: " / draft",
            style: PageTextStyle {
                font: OverlayFont::Serif,
                size_points: 12.0,
                color: [0; 3],
            },
            edge: PageEdge {
                alignment: PageAlignment::Right,
                top: false,
                margin_points: 15.0,
            },
        },
        &browser,
        &target,
        || false,
    )?;
    assert!(extract_page(&target, 1)?.contains("Leaf IX / draft"));
    assert!(!extract_page(&target, 2)?.contains("Leaf"));
    assert!(extract_page(&target, 3)?.contains("Leaf X / draft"));
    Ok(())
}

#[test]
#[ignore = "requires QPDF, Chromium and Poppler"]
fn applies_header_and_footer_tokens_with_physical_page_numbers()
-> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::pdf::{PageAlignment, PageTextStyle};
    let qpdf = PathBuf::from(env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF"));
    let browser = PathBuf::from(env::var_os("BYTECRAFT_CHROMIUM").expect("BYTECRAFT_CHROMIUM"));
    let engine = Qpdf::new(&qpdf, Duration::from_secs(45))?;
    let work = tempfile::tempdir()?;
    let a = work.path().join("one.pdf");
    let b = work.path().join("two.pdf");
    common::write_pdf(&a, "Original one")?;
    common::write_pdf(&b, "Original two")?;
    let merged = work.path().join("merged.pdf");
    engine.merge(&[a, b], &merged, || false)?;
    let target = work.path().join("header-footer.pdf");
    engine.finish_pages(
        &merged,
        Some(std::slice::from_ref(&(2..=2))),
        PageFinishing::HeaderFooter {
            header: "Report heading",
            footer: "Physical {page} of {pages}",
            margin_points: 12.0,
            header_align: PageAlignment::Left,
            footer_align: PageAlignment::Right,
            style: PageTextStyle {
                font: OverlayFont::Sans,
                size_points: 12.0,
                color: [0; 3],
            },
        },
        &browser,
        &target,
        || false,
    )?;
    assert!(!extract_page(&target, 1)?.contains("Report heading"));
    let text = extract_page(&target, 2)?;
    assert!(
        text.contains("Report heading")
            && text.contains("Physical 2 of 2")
            && text.contains("Original two"),
        "{text}"
    );
    Ok(())
}

#[test]
#[ignore = "requires QPDF"]
fn removes_watermark_annotations_and_keeps_other_annotations()
-> Result<(), Box<dyn std::error::Error>> {
    let qpdf = PathBuf::from(env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF"));
    let engine = Qpdf::new(&qpdf, Duration::from_secs(45))?;
    let work = tempfile::tempdir()?;
    let base = work.path().join("base.pdf");
    common::write_pdf(&base, "Original content")?;
    let patch = work.path().join("patch.json");
    fs::write(
        &patch,
        r#"{"qpdf":[{"jsonversion":2},{
        "obj:3 0 R":{"value":{"/Type":"/Page","/Parent":"2 0 R","/MediaBox":[0,0,200,200],
            "/Contents":"4 0 R","/Resources":{"/Font":{"/F1":"5 0 R"}},"/Annots":"6 0 R"}},
        "obj:6 0 R":{"value":["7 0 R","8 0 R"]},
        "obj:7 0 R":{"value":{"/Type":"/Annot","/Subtype":"/Watermark","/Rect":[10,10,190,80]}},
        "obj:8 0 R":{"value":{"/Type":"/Annot","/Subtype":"/Text","/Rect":[10,100,30,120],
            "/Contents":"u:Keep this note"}}
    }]}"#,
    )?;
    let marked = work.path().join("marked.pdf");
    let status = Command::new(&qpdf)
        .arg(base)
        .arg(&marked)
        .arg(format!("--update-from-json={}", patch.display()))
        .status()?;
    assert!(status.success());
    let result = work.path().join("result.pdf");
    engine.remove_watermarks(&marked, &result, || false)?;
    let inspected = Command::new(qpdf)
        .args(["--json=2", "--json-key=qpdf"])
        .arg(result)
        .output()?;
    assert!(inspected.status.success());
    let content = String::from_utf8(inspected.stdout)?;
    assert!(!content.contains("/Watermark"));
    assert!(content.contains("Keep this note"));
    Ok(())
}
