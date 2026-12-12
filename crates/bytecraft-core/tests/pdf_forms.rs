use bytecraft_core::pdf::{FormEdit, FormValue, Qpdf};
use std::{env, fs, path::Path, time::Duration};

#[test]
#[ignore = "requires QPDF"]
fn fills_text_and_checkbox_fields() -> Result<(), Box<dyn std::error::Error>> {
    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF");
    let engine = Qpdf::new(Path::new(&qpdf), Duration::from_secs(30))?;
    let work = tempfile::tempdir()?;
    let source = work.path().join("form.pdf");
    let original = include_bytes!("fixtures/simple-form.pdf");
    fs::write(&source, original)?;
    let fields = engine.form_fields(&source, || false)?;
    assert_eq!(fields.len(), 2);
    let edits = [
        FormEdit {
            id: fields[0].id.clone(),
            value: FormValue::Text("Taylor Example".into()),
        },
        FormEdit {
            id: fields[1].id.clone(),
            value: FormValue::Checked(true),
        },
    ];
    let filled = work.path().join("filled.pdf");
    assert_eq!(
        engine
            .fill_and_sign(&source, &edits, None, &filled, || false)?
            .pages,
        1
    );
    let result = engine.form_fields(&filled, || false)?;
    assert_eq!(result[0].value, edits[0].value);
    assert_eq!(result[1].value, edits[1].value);
    assert_eq!(fs::read(&source)?, original);
    Ok(())
}

#[test]
#[ignore = "requires QPDF, Chromium and Poppler"]
fn fills_and_signs_in_one_copy() -> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::pdf::{
        FormSignature, ImageOverlay, OverlayPosition, RasterExport, RasterFormat,
    };
    use std::{io::Cursor, num::NonZeroU32, path::PathBuf};

    let qpdf = PathBuf::from(env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF"));
    let browser = PathBuf::from(env::var_os("BYTECRAFT_CHROMIUM").expect("BYTECRAFT_CHROMIUM"));
    let poppler = PathBuf::from(env::var_os("BYTECRAFT_POPPLER").expect("BYTECRAFT_POPPLER"));
    let renderer = poppler.join(format!("pdftocairo{}", env::consts::EXE_SUFFIX));
    let engine = Qpdf::new(&qpdf, Duration::from_secs(45))?;
    let work = tempfile::tempdir()?;
    let source = work.path().join("form.pdf");
    let original = include_bytes!("fixtures/simple-form.pdf");
    fs::write(&source, original)?;
    let field = &engine.form_fields(&source, || false)?[0];
    let edit = FormEdit {
        id: field.id.clone(),
        value: FormValue::Text("Signed Example".into()),
    };
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        30,
        10,
        image::Rgba([0, 0, 230, 255]),
    ))
    .write_to(&mut png, image::ImageFormat::Png)?;
    let result = work.path().join("signed-form.pdf");
    engine.fill_and_sign(
        &source,
        std::slice::from_ref(&edit),
        Some(FormSignature {
            image: ImageOverlay {
                bytes: png.get_ref(),
                width_fraction: 0.25,
            },
            position: OverlayPosition {
                page: NonZeroU32::MIN,
                x: 0.5,
                y: 0.8,
                degrees: 0.0,
            },
            browser: &browser,
        }),
        &result,
        || false,
    )?;
    assert_eq!(engine.form_fields(&result, || false)?[0].value, edit.value);
    let images = engine.render_pages(
        &result,
        RasterExport {
            ranges: None,
            dpi: 72,
            format: RasterFormat::Png { transparent: false },
        },
        &renderer,
        &work.path().join("rendered"),
        || false,
    )?;
    let page = image::open(images.directory.join("page-0001.png"))?.into_rgb8();
    assert!(
        page.pixels()
            .any(|pixel| pixel.0[2] > 180 && pixel.0[0] < 20 && pixel.0[1] < 20)
    );
    assert_eq!(fs::read(&source)?, original);
    Ok(())
}
