use bytecraft_core::pdf::{ImageLayout, ImagePageOptions, PdfError, Qpdf};
use image::{ImageBuffer, Rgb, RgbImage, Rgba};
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn combines_supported_images_with_order_alpha_and_original_jpeg()
-> Result<(), Box<dyn std::error::Error>> {
    let executable = PathBuf::from(std::env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF"));
    let engine = Qpdf::new(&executable, Duration::from_secs(15))?;
    let workspace = tempfile::tempdir()?;
    let jpeg = workspace.path().join("first photo résumé.jpg");
    let png = workspace.path().join("overlay.png");
    let webp = workspace.path().join("third.webp");
    let bmp = workspace.path().join("fourth.bmp");
    let tiff = workspace.path().join("fifth.tiff");
    let rgb = |width, height| RgbImage::from_pixel(width, height, Rgb([190, 50, 25]));
    rgb(100, 50).save(&jpeg)?;
    let transparent = ImageBuffer::from_pixel(60, 100, Rgba([0x0102_u16, 0x0304, 0x0506, 0x0789]));
    transparent.save(&png)?;
    rgb(30, 40).save(&webp)?;
    rgb(45, 35).save(&bmp)?;
    rgb(80, 70).save(&tiff)?;
    let original_jpeg = fs::read(&jpeg)?;
    let output = workspace.path().join("images.pdf");
    let settings = ImagePageOptions {
        width_points: 240.0,
        height_points: 160.0,
        margin_points: 20.0,
        layout: ImageLayout::Fit,
    };
    let ordered = [png, jpeg.clone(), tiff, bmp, webp];
    let result = engine.images_to_pdf(&ordered, settings, &output, || false)?;
    assert_eq!(result.pages, 5);
    assert_eq!(fs::read(jpeg)?, original_jpeg);

    let inspect = |path: &Path| -> Result<Value, Box<dyn std::error::Error>> {
        let output = Command::new(&executable)
            .args(["--json=2", "--json-key=pages", "--json-key=qpdf"])
            .arg(path)
            .output()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(serde_json::from_slice(&output.stdout)?)
    };
    let doc = inspect(&output)?;
    let mut got = Vec::new();
    for page in doc["pages"].as_array().unwrap() {
        let image = &page["images"][0];
        got.push((
            image["width"].as_u64().unwrap(),
            image["height"].as_u64().unwrap(),
        ));
        let id = page["object"].as_str().unwrap();
        assert_eq!(
            doc["qpdf"][1][format!("obj:{id}")]["value"]["/MediaBox"],
            json!([0, 0, 240.0, 160.0])
        );
    }
    assert_eq!(got, [(60, 100), (100, 50), (80, 70), (45, 35), (30, 40)]);
    let image = |index: usize| doc["pages"][index]["images"][0]["object"].as_str().unwrap();
    let stream = |path: &Path, id: &str, raw| -> io::Result<Vec<u8>> {
        let id = id.split_whitespace().next().unwrap();
        let result = Command::new(&executable)
            .arg(format!("--show-object={id}"))
            .arg(if raw {
                "--raw-stream-data"
            } else {
                "--filtered-stream-data"
            })
            .arg(path)
            .output()?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(result.stdout)
    };
    assert_eq!(stream(&output, image(1), true)?, original_jpeg);
    let alpha = doc["qpdf"][1][format!("obj:{}", image(0))]["stream"]["dict"]["/SMask"]
        .as_str()
        .unwrap();
    assert_eq!(stream(&output, alpha, false)?, [0x07, 0x89].repeat(6000));
    assert_eq!(
        stream(&output, image(0), false)?,
        [1, 2, 3, 4, 5, 6].repeat(6000)
    );
    let jpeg_content = doc["pages"][1]["contents"][0].as_str().unwrap();
    assert!(
        String::from_utf8(stream(&output, jpeg_content, false)?)?
            .contains("200.000000 0 0 100.000000 20.000000 30.000000 cm")
    );

    let filled = workspace.path().join("filled.pdf");
    engine.images_to_pdf(
        &ordered[1..2],
        ImagePageOptions {
            layout: ImageLayout::Fill,
            ..settings
        },
        &filled,
        || false,
    )?;
    let fill = inspect(&filled)?;
    let contents = fill["pages"][0]["contents"][0].as_str().unwrap();
    let commands = String::from_utf8(stream(&filled, contents, false)?)?;
    assert!(commands.contains("20.000000 20.000000 200.000000 120.000000 re W n"));
    assert!(commands.contains("240.000000 0 0 120.000000 0.000000 20.000000 cm"));
    let extracted = workspace.path().join("split-check.pdf");
    engine.extract_pages(&output, &[1..=2, 5..=5], &extracted, || false)?;
    assert_eq!(inspect(&extracted)?["pages"].as_array().unwrap().len(), 3);

    let invalid = workspace.path().join("broken.jpg");
    fs::write(&invalid, b"\xff\xd8\xfftruncated")?;
    let destination = workspace.path().join("failed.pdf");
    assert!(matches!(
        engine.images_to_pdf(
            &[ordered[0].clone(), invalid],
            settings,
            &destination,
            || false
        ),
        Err(PdfError::InputFailed { input: 2, .. })
    ));
    assert!(!destination.exists());
    assert!(matches!(
        engine.images_to_pdf(&ordered, settings, &destination, || true),
        Err(PdfError::Cancelled)
    ));
    assert!(!destination.exists());
    assert!(
        matches!(engine.images_to_pdf(&ordered, settings, &output, || false),
        Err(PdfError::Io(error)) if error.kind() == io::ErrorKind::AlreadyExists)
    );
    Ok(())
}
