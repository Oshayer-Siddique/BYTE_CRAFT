mod common;

use bytecraft_core::pdf::{PdfError, Qpdf, SplitMode};
use std::{fs, num::NonZeroU32, path::PathBuf, process::Command, time::Duration};

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn splits_real_pdfs_and_publishes_only_complete_results() -> Result<(), Box<dyn std::error::Error>>
{
    let executable = PathBuf::from(std::env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF"));
    let qpdf = Qpdf::new(&executable, Duration::from_secs(15))?;
    let workspace = tempfile::tempdir()?;
    let mut pages = Vec::new();
    for page in 1..=3 {
        let path = workspace.path().join(format!("input-{page}.pdf"));
        common::write_pdf(&path, &format!("marker {page}"))?;
        pages.push(path);
    }
    let source = workspace.path().join("source résumé.pdf");
    qpdf.merge(&pages, &source, || false)?;
    let source_bytes = fs::read(&source)?;

    for (folder, mode, expected) in [
        (
            "single-pages",
            SplitMode::Every(NonZeroU32::MIN),
            &[1, 1, 1][..],
        ),
        (
            "groups",
            SplitMode::Every(NonZeroU32::new(2).unwrap()),
            &[2, 1][..],
        ),
        ("ranges", SplitMode::Ranges(&[3..=3, 1..=2]), &[1, 2][..]),
    ] {
        let destination = workspace.path().join(folder);
        let result = qpdf.split(&source, mode, &destination, || false)?;
        assert_eq!(result.parts, expected.len());
        assert_eq!(result.directory, destination.canonicalize()?);
        assert_eq!(destination.read_dir()?.count(), expected.len());
        let mut total_bytes = 0;
        for (index, pages) in expected.iter().enumerate() {
            let part = destination.join(format!("part-{:03}.pdf", index + 1));
            total_bytes += fs::metadata(&part)?.len();
            let count = Command::new(&executable)
                .arg("--show-npages")
                .arg(part)
                .output()?;
            assert!(count.status.success());
            assert_eq!(
                std::str::from_utf8(&count.stdout)?.trim().parse::<u32>()?,
                *pages
            );
        }
        assert_eq!(result.output_bytes, total_bytes);
        assert!(matches!(
            qpdf.split(&source, mode, &destination, || false),
            Err(PdfError::Io(error)) if error.kind() == std::io::ErrorKind::AlreadyExists
        ));
    }

    let invalid = workspace.path().join("invalid");
    assert!(matches!(
        qpdf.split(
            &source,
            SplitMode::Ranges(std::slice::from_ref(&(2..=4))),
            &invalid,
            || false
        ),
        Err(PdfError::InvalidInput(_))
    ));
    assert!(!invalid.exists());

    let cancelled = workspace.path().join("cancelled");
    let outcome = qpdf.split(
        &source,
        SplitMode::Every(NonZeroU32::MIN),
        &cancelled,
        || {
            fs::read_dir(workspace.path())
                .into_iter()
                .flatten()
                .flatten()
                .any(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(".bytecraft-")
                        && entry.path().join("part-001.pdf").is_file()
                })
        },
    );
    assert!(matches!(outcome, Err(PdfError::Cancelled)));
    assert!(!cancelled.exists());
    assert!(!workspace.path().read_dir()?.flatten().any(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .starts_with(".bytecraft-")
    }));
    assert_eq!(fs::read(source)?, source_bytes);
    Ok(())
}
