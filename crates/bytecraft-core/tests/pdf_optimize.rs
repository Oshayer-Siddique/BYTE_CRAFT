mod common;

use bytecraft_core::pdf::{OptimizeOptions, PdfError, Qpdf};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn optimizes_pdf_structure_and_applies_document_options() -> Result<(), Box<dyn std::error::Error>>
{
    let executable = PathBuf::from(std::env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF"));
    let qpdf = Qpdf::new(&executable, Duration::from_secs(15))?;
    let workspace = tempfile::tempdir()?;
    let input = workspace.path().join("original résumé.pdf");
    write_metadata_pdf(&input)?;
    let original = fs::read(&input)?;

    let normal = workspace.path().join("optimized.pdf");
    qpdf.optimize(&input, OptimizeOptions::default(), &normal, || false)?;
    let inspect = |file: &Path| {
        let check = Command::new(&executable)
            .args(["--qdf", "--stream-data=uncompress"])
            .arg(file)
            .arg("-")
            .output()
            .unwrap();
        assert!(
            check.status.success(),
            "{}",
            String::from_utf8_lossy(&check.stderr)
        );
        String::from_utf8_lossy(&check.stdout).into_owned()
    };
    let normal_pdf = inspect(&normal);
    assert!(normal_pdf.contains("Document property marker"));
    assert!(normal_pdf.contains("Embedded XMP marker"));
    assert!(normal_pdf.contains("Visible page text"));
    assert!(normal_pdf.contains("/FUnused"));
    assert!(!normal_pdf.contains("Unreferenced object marker"));

    let options = OptimizeOptions {
        fast_web_view: true,
        remove_metadata: true,
    };
    let web = workspace.path().join("optimized web résumé.pdf");
    let result = qpdf.optimize(&input, options, &web, || false)?;
    assert_eq!(result.pages, 1);
    assert_eq!(result.output_bytes, fs::metadata(&web)?.len());
    assert_eq!(fs::read(&input)?, original);
    let web_pdf = inspect(&web);
    assert!(!web_pdf.contains("Document property marker"));
    assert!(!web_pdf.contains("Embedded XMP marker"));
    assert!(web_pdf.contains("Visible page text"));
    let linearization = Command::new(&executable)
        .arg("--check-linearization")
        .arg(&web)
        .output()?;
    assert!(linearization.status.success());
    assert!(String::from_utf8_lossy(&linearization.stdout).contains("no linearization errors"));
    let unavailable = workspace.path().join("unpublished.pdf");
    assert!(matches!(
        qpdf.optimize(&input, options, &unavailable, || true),
        Err(PdfError::Cancelled)
    ));
    let signed = workspace.path().join("signed.pdf");
    common::write_pdf_with_signature_marker(&signed, "signed fixture", true)?;
    assert!(matches!(
        qpdf.optimize(&signed, options, &unavailable, || false),
        Err(PdfError::SignedDocument)
    ));
    assert!(!unavailable.exists());
    common::write_pdf(&unavailable, "Existing output")?;
    let collision = fs::read(&unavailable)?;
    assert!(matches!(
        qpdf.optimize(&input, options, &unavailable, || false),
        Err(PdfError::Io(error)) if error.kind() == std::io::ErrorKind::AlreadyExists
    ));
    assert_eq!(fs::read(&unavailable)?, collision);
    Ok(())
}

fn write_metadata_pdf(path: &Path) -> std::io::Result<()> {
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let content = "BT /F1 16 Tf 40 140 Td (Visible page text) Tj ET\n";
    let xmp = "<root>Embedded XMP marker</root>\n";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /Metadata 7 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /FUnused 6 0 R >> >> >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_owned(),
        format!("<< /Type /Metadata /Subtype /XML /Length {} >>\nstream\n{xmp}endstream", xmp.len()),
        "<< /Author (Document property marker) >>".to_owned(),
        "<< /Producer (Unreferenced object marker) >>".to_owned(),
    ];
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        write!(pdf, "{} 0 obj\n{object}\nendobj\n", index + 1)?;
    }
    let xref = pdf.len();
    write!(pdf, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1)?;
    for offset in offsets {
        writeln!(pdf, "{offset:010} 00000 n ")?;
    }
    write!(
        pdf,
        "trailer\n<< /Size {} /Root 1 0 R /Info 8 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    )?;
    fs::write(path, pdf)
}

#[test]
#[ignore = "requires a real QPDF executable"]
fn reads_updates_and_removes_metadata_without_changing_the_input()
-> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::pdf::{MetadataChange, MetadataField};
    let executable = PathBuf::from(std::env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF"));
    let qpdf = Qpdf::new(&executable, Duration::from_secs(20))?;
    let work = tempfile::tempdir()?;
    let source = work.path().join("metadata.pdf");
    write_metadata_pdf(&source)?;
    let original = fs::read(&source)?;
    let info = qpdf.read_metadata(&source, || false)?;
    assert_eq!(info.fields[1].as_deref(), Some("Document property marker"));
    assert!(info.has_xmp);
    let updated = work.path().join("updated.pdf");
    qpdf.edit_metadata(
        &source,
        &[
            MetadataChange {
                field: MetadataField::Title,
                value: Some("Résumé & review"),
            },
            MetadataChange {
                field: MetadataField::Modified,
                value: Some("2024-02-29T13:14:15Z"),
            },
        ],
        false,
        &updated,
        || false,
    )?;
    let info = qpdf.read_metadata(&updated, || false)?;
    assert_eq!(info.fields[0].as_deref(), Some("Résumé & review"));
    assert_eq!(info.fields[1].as_deref(), Some("Document property marker"));
    assert_eq!(info.fields[7].as_deref(), Some("D:20240229131415Z"));
    assert!(info.has_xmp);
    let cleaned = work.path().join("cleaned.pdf");
    qpdf.edit_metadata(
        &updated,
        &[MetadataChange {
            field: MetadataField::Author,
            value: None,
        }],
        true,
        &cleaned,
        || false,
    )?;
    let info = qpdf.read_metadata(&cleaned, || false)?;
    assert_eq!(info.fields[1], None);
    assert!(!info.has_xmp);
    assert_eq!(fs::read(&source)?, original);

    let plain = work.path().join("plain.pdf");
    common::write_pdf(&plain, "plain")?;
    let fresh = work.path().join("new-info.pdf");
    qpdf.edit_metadata(
        &plain,
        &[MetadataChange {
            field: MetadataField::Producer,
            value: Some("New producer"),
        }],
        false,
        &fresh,
        || false,
    )?;
    assert_eq!(
        qpdf.read_metadata(&fresh, || false)?.fields[5].as_deref(),
        Some("New producer")
    );
    let rejected = work.path().join("rejected.pdf");
    assert!(
        qpdf.edit_metadata(
            &plain,
            &[MetadataChange {
                field: MetadataField::Created,
                value: Some("2023-02-29")
            }],
            false,
            &rejected,
            || false
        )
        .is_err()
    );
    assert!(!rejected.exists());
    Ok(())
}
