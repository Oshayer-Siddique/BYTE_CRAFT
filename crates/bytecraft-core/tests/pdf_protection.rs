mod common;

use bytecraft_core::pdf::{PdfError, PdfPrinting, PdfProtection, Qpdf};
use std::{
    env, fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

pub(crate) fn protected(engine: &Qpdf, source: &Path, output: &Path) -> Result<(), PdfError> {
    engine.protect(
        source,
        PdfProtection {
            open_password: "reader example 9",
            owner_password: "owner example 87",
            printing: PdfPrinting::Low,
            allow_copy: false,
            allow_changes: false,
        },
        output,
        || false,
    )?;
    Ok(())
}

#[test]
#[ignore = "requires QPDF 11.7 or later"]
fn protects_copy_and_preserves_original_and_permissions() -> Result<(), Box<dyn std::error::Error>>
{
    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF");
    let engine = Qpdf::new(Path::new(&qpdf), Duration::from_secs(40))?;
    let work = tempfile::tempdir()?;
    let source = work.path().join("original.pdf");
    common::write_pdf(&source, "Protected document")?;
    let bytes = fs::read(&source)?;
    let encrypted = work.path().join("protected.pdf");
    protected(&engine, &source, &encrypted)?;
    assert_eq!(fs::read(&source)?, bytes);
    assert_eq!(
        Command::new(&qpdf)
            .arg("--requires-password")
            .arg(&encrypted)
            .status()?
            .code(),
        Some(0)
    );
    assert_eq!(
        password_status(Path::new(&qpdf), &encrypted, "reader example 9")?,
        Some(3)
    );
    assert_eq!(
        password_status(Path::new(&qpdf), &encrypted, "wrong")?,
        Some(0)
    );
    assert!(protected(&engine, &source, &encrypted).is_err());
    let signed = work.path().join("signed.pdf");
    common::write_pdf_with_signature_marker(&signed, "signed", true)?;
    assert!(matches!(
        protected(&engine, &signed, &work.path().join("rejected.pdf")),
        Err(PdfError::SignedDocument)
    ));
    Ok(())
}

fn password_status(qpdf: &Path, pdf: &Path, password: &str) -> Result<Option<i32>, std::io::Error> {
    let mut child = Command::new(qpdf)
        .args(["--password-file=-", "--requires-password"])
        .arg(pdf)
        .stdin(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    writeln!(input, "{password}")?;
    drop(input);
    Ok(child.wait()?.code())
}

#[test]
#[ignore = "requires QPDF 11.7 or later"]
fn unlocks_with_valid_password_and_rejects_wrong_password_and_plain_input()
-> Result<(), Box<dyn std::error::Error>> {
    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF");
    let engine = Qpdf::new(Path::new(&qpdf), Duration::from_secs(40))?;
    let work = tempfile::tempdir()?;
    let source = work.path().join("original.pdf");
    common::write_pdf(&source, "Protected document")?;
    let encrypted = work.path().join("protected.pdf");
    protected(&engine, &source, &encrypted)?;
    let bytes = fs::read(&encrypted)?;
    let unlocked = work.path().join("unlocked.pdf");
    assert!(
        engine
            .unlock(&encrypted, "wrong", &unlocked, || false)
            .unwrap_err()
            .to_string()
            .contains("did not unlock")
    );
    assert!(!unlocked.exists());
    assert!(
        engine
            .unlock(&source, "", &unlocked, || false)
            .unwrap_err()
            .to_string()
            .contains("already unencrypted")
    );
    let result = engine.unlock(&encrypted, "reader example 9", &unlocked, || false)?;
    assert_eq!(result.pages, 1);
    assert_eq!(
        Command::new(&qpdf)
            .arg("--requires-password")
            .arg(&unlocked)
            .status()?
            .code(),
        Some(2)
    );
    assert_eq!(fs::read(&encrypted)?, bytes);
    assert!(
        engine
            .unlock(
                &encrypted,
                "owner example 87",
                &work.path().join("owner-copy.pdf"),
                || false
            )
            .is_ok()
    );
    Ok(())
}
