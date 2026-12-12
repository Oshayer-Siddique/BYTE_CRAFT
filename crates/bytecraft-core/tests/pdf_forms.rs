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
