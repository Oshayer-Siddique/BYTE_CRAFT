mod common;

use bytecraft_core::pdf::{PdfError, Qpdf};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

fn engine() -> Result<(Qpdf, PathBuf), std::io::Error> {
    let executable = PathBuf::from(std::env::var_os("BYTECRAFT_QPDF").expect("set BYTECRAFT_QPDF"));
    Ok((Qpdf::new(&executable, Duration::from_secs(15))?, executable))
}

fn source(engine: &Qpdf, directory: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let mut inputs = Vec::new();
    for index in 1..=4 {
        let path = directory.join(format!("page-{index}.pdf"));
        common::write_pdf(&path, &format!("page marker {index}"))?;
        inputs.push(path);
    }
    let source = directory.join("source.pdf");
    engine.merge(&inputs, &source, || false)?;
    Ok(source)
}

fn readable_pdf(qpdf: &Path, input: &Path, output: &Path) -> Result<String, std::io::Error> {
    let status = Command::new(qpdf)
        .args(["--qdf", "--stream-data=uncompress"])
        .args([input, output])
        .status()?;
    assert!(status.success());
    Ok(String::from_utf8_lossy(&fs::read(output)?).into_owned())
}

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn removes_overlapping_ranges_once_and_rejects_removing_every_page()
-> Result<(), Box<dyn std::error::Error>> {
    let (qpdf, executable) = engine()?;
    let directory = tempfile::tempdir()?;
    let source = source(&qpdf, directory.path())?;
    let original = fs::read(&source)?;
    let destination = directory.path().join("remaining.pdf");
    let result = qpdf.remove_pages(&source, &[3..=3, 2..=3], &destination, || false)?;
    assert_eq!(result.pages, 2);
    let text = readable_pdf(
        &executable,
        &destination,
        &directory.path().join("check.qdf"),
    )?;
    assert!(text.find("page marker 1").unwrap() < text.find("page marker 4").unwrap());
    assert!(!text.contains("page marker 2") && !text.contains("page marker 3"));

    let rejected = directory.path().join("rejected.pdf");
    for ranges in [
        std::slice::from_ref(&(1..=4)),
        std::slice::from_ref(&(4..=5)),
        &[][..],
    ] {
        assert!(matches!(
            qpdf.remove_pages(&source, ranges, &rejected, || false),
            Err(PdfError::InvalidInput(_))
        ));
        assert!(!rejected.exists());
    }
    assert_eq!(fs::read(source)?, original);
    Ok(())
}

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn applies_a_complete_page_permutation_and_rejects_invalid_orders()
-> Result<(), Box<dyn std::error::Error>> {
    let (qpdf, executable) = engine()?;
    let directory = tempfile::tempdir()?;
    let source = source(&qpdf, directory.path())?;
    let original = fs::read(&source)?;
    let destination = directory.path().join("reordered.pdf");
    let result = qpdf.reorder_pages(&source, &[4, 2, 1, 3], &destination, || false)?;
    assert_eq!(result.pages, 4);
    let text = readable_pdf(
        &executable,
        &destination,
        &directory.path().join("order.qdf"),
    )?;
    let positions = [4, 2, 1, 3].map(|page| text.find(&format!("page marker {page}")).unwrap());
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));

    let rejected = directory.path().join("invalid-order.pdf");
    for order in [&[1, 2, 3][..], &[1, 2, 3, 3], &[0, 2, 3, 4], &[1, 2, 3, 5]] {
        assert!(matches!(
            qpdf.reorder_pages(&source, order, &rejected, || false),
            Err(PdfError::InvalidInput(_))
        ));
        assert!(!rejected.exists());
    }
    assert_eq!(fs::read(source)?, original);
    Ok(())
}

fn page_rotations(qpdf: &Path, path: &Path) -> Result<Vec<i64>, Box<dyn std::error::Error>> {
    let output = Command::new(qpdf)
        .args(["--json=2", "--json-key=pages", "--json-key=qpdf"])
        .arg(path)
        .output()?;
    assert!(output.status.success());
    let document: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let objects = &document["qpdf"][1];
    let rotations = document["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|page| {
            let key = format!("obj:{}", page["object"].as_str().unwrap());
            objects[&key]["value"]["/Rotate"]
                .as_i64()
                .unwrap_or_default()
        })
        .collect();
    Ok(rotations)
}

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn rotates_selected_pages_once_and_applies_all_page_rotation_relatively()
-> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::pdf::ClockwiseRotation::{Half, Quarter, ThreeQuarters};

    let (qpdf, executable) = engine()?;
    let directory = tempfile::tempdir()?;
    let source = source(&qpdf, directory.path())?;
    let original = fs::read(&source)?;
    let selected = directory.path().join("rotated-selected.pdf");
    qpdf.rotate_pages(&source, Quarter, Some(&[2..=3, 3..=3]), &selected, || false)?;
    assert_eq!(page_rotations(&executable, &selected)?, [0, 90, 90, 0]);

    let all = directory.path().join("rotated-all.pdf");
    qpdf.rotate_pages(&selected, ThreeQuarters, None, &all, || false)?;
    assert_eq!(page_rotations(&executable, &all)?, [270, 0, 0, 270]);

    let half = directory.path().join("rotated-half.pdf");
    qpdf.rotate_pages(&source, Half, None, &half, || false)?;
    assert_eq!(page_rotations(&executable, &half)?, [180; 4]);

    let rejected = directory.path().join("bad-rotation.pdf");
    assert!(matches!(
        qpdf.rotate_pages(
            &source,
            Quarter,
            Some(std::slice::from_ref(&(5..=5))),
            &rejected,
            || false
        ),
        Err(PdfError::InvalidInput(_))
    ));
    assert!(!rejected.exists());
    assert_eq!(fs::read(source)?, original);
    Ok(())
}
