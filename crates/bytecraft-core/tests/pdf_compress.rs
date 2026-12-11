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
        jpeg_quality: None,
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

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn presets_change_eligible_image_encoding_without_resampling()
-> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::pdf::CompressionMode;
    let executable = PathBuf::from(std::env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF"));
    let qpdf = Qpdf::new(&executable, Duration::from_secs(15))?;
    let workspace = tempfile::tempdir()?;
    let input = workspace.path().join("scan résumé.pdf");
    write_image_pdf(&input)?;
    let original = fs::read(&input)?;
    let supported = Command::new(&executable)
        .arg("--help=--jpeg-quality")
        .output()?
        .status
        .success();
    let balanced = workspace.path().join("balanced.pdf");
    if !supported {
        assert!(
            matches!(qpdf.compress(&input, CompressionMode::Balanced, &balanced, || false),
            Err(PdfError::InvalidInput(message)) if message.contains("QPDF 12.1"))
        );
        assert!(!balanced.exists());
        return Ok(());
    }

    let mut sizes = Vec::new();
    for (mode, quality, path) in [
        (CompressionMode::Balanced, 85, balanced),
        (
            CompressionMode::Strong,
            55,
            workspace.path().join("strong.pdf"),
        ),
        (
            CompressionMode::Custom { jpeg_quality: 40 },
            40,
            workspace.path().join("custom.pdf"),
        ),
    ] {
        let CompressionResult::Compressed {
            pdf,
            output_bytes,
            jpeg_quality,
            ..
        } = qpdf.compress(&input, mode, &path, || false)?
        else {
            panic!("expected a smaller PDF");
        };
        assert_eq!(jpeg_quality, Some(quality));
        assert_eq!(pdf.pages, 1);
        sizes.push(output_bytes);
        let list = Command::new(&executable)
            .args(["--json=2", "--json-key=pages"])
            .arg(&path)
            .output()?;
        assert!(list.status.success());
        let data: serde_json::Value = serde_json::from_slice(&list.stdout)?;
        let image = &data["pages"][0]["images"][0];
        assert_eq!(image["filter"], serde_json::json!(["/DCTDecode"]));
        assert_eq!(image["width"], 256);
        assert_eq!(image["height"], 256);
        let streams = Command::new(&executable)
            .args(["--qdf", "--stream-data=uncompress"])
            .arg(&path)
            .arg("-")
            .output()?;
        assert!(streams.status.success());
        assert!(String::from_utf8_lossy(&streams.stdout).contains("Scan text marker"));
    }
    assert!(sizes[2] < sizes[1] && sizes[1] < sizes[0] && sizes[0] < original.len() as u64);
    assert_eq!(fs::read(input)?, original);
    Ok(())
}

fn write_image_pdf(path: &std::path::Path) -> std::io::Result<()> {
    use std::io::Write;
    let mut pixels = Vec::with_capacity(256 * 256 * 3);
    let mut state = 43_u32;
    for _ in 0..256 * 256 * 3 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        pixels.push((state >> 24) as u8);
    }
    let content =
        "q 180 0 0 180 10 10 cm /Im0 Do Q\nBT /F1 10 Tf 10 190 Td (Scan text marker) Tj ET\n";
    let mut image = format!("<< /Type /XObject /Subtype /Image /Width 256 /Height 256 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {} >>\nstream\n", pixels.len()).into_bytes();
    image.extend(pixels);
    image.extend_from_slice(b"\nendstream");
    let objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /XObject << /Im0 5 0 R >> /Font << /F1 6 0 R >> >> >>".to_vec(),
        format!("<< /Length {} >>\nstream\n{content}endstream", content.len()).into_bytes(),
        image,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        writeln!(pdf, "{} 0 obj", index + 1)?;
        pdf.extend_from_slice(object);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref = pdf.len();
    write!(pdf, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1)?;
    for offset in offsets {
        writeln!(pdf, "{offset:010} 00000 n ")?;
    }
    write!(
        pdf,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    )?;
    fs::write(path, pdf)
}

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn target_compression_respects_the_size_and_quality_limits()
-> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::pdf::CompressionTarget;
    use std::num::NonZeroU64;

    let executable = PathBuf::from(std::env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF"));
    let qpdf = Qpdf::new(&executable, Duration::from_secs(20))?;
    let workspace = tempfile::tempdir()?;
    let text = workspace.path().join("text.pdf");
    common::write_pdf(&text, &"Selectable PDF text ".repeat(400))?;
    let image = workspace.path().join("image.pdf");
    write_image_pdf(&image)?;
    let output = workspace.path().join("target.pdf");
    let target = |size, minimum_jpeg_quality| CompressionTarget {
        bytes: NonZeroU64::new(size).unwrap(),
        minimum_jpeg_quality,
    };
    let CompressionResult::Compressed {
        output_bytes,
        jpeg_quality: None,
        ..
    } = qpdf.compress_to_target(&text, target(1_000, Some(55)), &output, || false)?
    else {
        panic!("expected the lossless candidate to satisfy the target");
    };
    assert!(output_bytes <= 1_000);
    let retained = workspace.path().join("already-fits.pdf");
    let result = qpdf.compress_to_target(&output, target(1_000, None), &retained, || false)?;
    assert_eq!(
        result,
        CompressionResult::NoSavings {
            input_bytes: output_bytes,
            candidate_bytes: output_bytes
        }
    );
    assert!(!retained.exists());

    if Command::new(&executable)
        .arg("--help=--jpeg-quality")
        .output()?
        .status
        .success()
    {
        let within = workspace.path().join("within-target.pdf");
        let CompressionResult::Compressed {
            output_bytes,
            jpeg_quality: Some(quality),
            ..
        } = qpdf.compress_to_target(&image, target(40_000, Some(40)), &within, || false)?
        else {
            panic!("expected to fit the target with an eligible image");
        };
        assert!(output_bytes <= 40_000);
        assert!((40..=95).contains(&quality));

        let missed = workspace.path().join("missed-target.pdf");
        let CompressionResult::Compressed {
            output_bytes,
            jpeg_quality: Some(quality),
            ..
        } = qpdf.compress_to_target(&image, target(1_000, Some(60)), &missed, || false)?
        else {
            panic!("expected a smaller copy even though the target is infeasible");
        };
        assert!(output_bytes > 1_000);
        assert!(output_bytes < fs::metadata(&image)?.len());
        assert!(quality >= 60);
    }
    let cancelled = workspace.path().join("cancelled.pdf");
    assert!(matches!(
        qpdf.compress_to_target(&image, target(1_000, None), &cancelled, || true),
        Err(PdfError::Cancelled)
    ));
    assert!(!cancelled.exists());
    Ok(())
}
