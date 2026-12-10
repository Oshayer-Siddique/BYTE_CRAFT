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

fn page_texts(qpdf: &Path, input: &Path) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let document = Command::new(qpdf)
        .args(["--json=2", "--json-key=pages"])
        .arg(input)
        .output()?;
    assert!(document.status.success());
    let document: serde_json::Value = serde_json::from_slice(&document.stdout)?;
    let mut result = Vec::new();
    for page in document["pages"].as_array().unwrap() {
        let mut text = String::new();
        for stream in page["contents"].as_array().unwrap() {
            let reference = stream.as_str().unwrap();
            let (number, generation) = reference
                .strip_suffix(" R")
                .unwrap()
                .split_once(' ')
                .unwrap();
            let contents = Command::new(qpdf)
                .args([
                    format!("--show-object={number},{generation}"),
                    "--filtered-stream-data".into(),
                ])
                .arg(input)
                .output()?;
            assert!(contents.status.success());
            text.push_str(std::str::from_utf8(&contents.stdout)?);
        }
        result.push(text);
    }
    Ok(result)
}

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn duplicates_selected_pages_at_the_requested_position() -> Result<(), Box<dyn std::error::Error>> {
    let (qpdf, executable) = engine()?;
    let directory = tempfile::tempdir()?;
    let source = source(&qpdf, directory.path())?;
    let original = fs::read(&source)?;
    let output = directory.path().join("duplicates.pdf");
    let duplicated = qpdf.duplicate_pages(&source, &[3..=3, 2..=3], 1, &output, || false)?;
    assert_eq!(duplicated.pages, 6);
    let pages = page_texts(&executable, &output)?;
    for (text, page) in pages.iter().zip([1, 2, 3, 2, 3, 4]) {
        assert!(text.contains(&format!("page marker {page}")));
    }

    let invalid = directory.path().join("rejected.pdf");
    assert!(matches!(
        qpdf.duplicate_pages(&source, std::slice::from_ref(&(2..=2)), 5, &invalid, || {
            false
        }),
        Err(PdfError::InvalidInput(_))
    ));
    assert!(!invalid.exists());
    assert_eq!(fs::read(source)?, original);
    Ok(())
}

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn inserts_donor_pages_in_the_middle_or_before_the_first_page()
-> Result<(), Box<dyn std::error::Error>> {
    let (qpdf, executable) = engine()?;
    let directory = tempfile::tempdir()?;
    let base = source(&qpdf, directory.path())?;
    let donor = directory.path().join("source donor.pdf");
    common::write_pdf(&donor, "donor marker")?;
    let base_original = fs::read(&base)?;
    let donor_original = fs::read(&donor)?;

    let output = directory.path().join("inserted.pdf");
    let result = qpdf.insert_pages(
        &base,
        &donor,
        Some(std::slice::from_ref(&(1..=1))),
        2,
        &output,
        || false,
    )?;
    assert_eq!(result.pages, 5);
    let pages = page_texts(&executable, &output)?;
    for (text, marker) in pages.iter().zip([
        "page marker 1",
        "page marker 2",
        "donor marker",
        "page marker 3",
        "page marker 4",
    ]) {
        assert!(text.contains(marker));
    }

    let first = directory.path().join("prepended.pdf");
    qpdf.insert_pages(&base, &donor, None, 0, &first, || false)?;
    assert!(page_texts(&executable, &first)?[0].contains("donor marker"));

    let rejected = directory.path().join("rejected.pdf");
    assert!(matches!(
        qpdf.insert_pages(
            &base,
            &donor,
            Some(std::slice::from_ref(&(2..=2))),
            1,
            &rejected,
            || false
        ),
        Err(PdfError::InvalidInput(_))
    ));
    assert!(!rejected.exists());
    assert_eq!(fs::read(base)?, base_original);
    assert_eq!(fs::read(donor)?, donor_original);
    Ok(())
}

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn inserts_blank_pages_before_or_after_with_the_requested_dimensions()
-> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::pdf::{BlankPages, PagePlacement};
    use std::num::{NonZeroU16, NonZeroU32};

    let (qpdf, executable) = engine()?;
    let directory = tempfile::tempdir()?;
    let source = source(&qpdf, directory.path())?;
    let original = fs::read(&source)?;
    let two = NonZeroU32::new(2).unwrap();
    let blank = BlankPages {
        width_points: 702.125,
        height_points: 410.5,
        count: NonZeroU16::new(2).unwrap(),
    };
    for (name, placement, offset) in [
        ("before.pdf", PagePlacement::Before(two), 1),
        ("after.pdf", PagePlacement::After(two), 2),
    ] {
        let destination = directory.path().join(name);
        assert_eq!(
            qpdf.insert_blank_pages(&source, blank, placement, &destination, || false)?
                .pages,
            6
        );
        let texts = page_texts(&executable, &destination)?;
        assert!(texts[offset..offset + 2].iter().all(String::is_empty));
        let remaining = texts.iter().filter(|text| !text.is_empty());
        for (index, text) in remaining.enumerate() {
            assert!(text.contains(&format!("page marker {}", index + 1)));
        }
        let output = Command::new(&executable)
            .args(["--json=2", "--json-key=pages", "--json-key=qpdf"])
            .arg(destination)
            .output()?;
        assert!(output.status.success());
        let value: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        for page in &value["pages"].as_array().unwrap()[offset..offset + 2] {
            let key = format!("obj:{}", page["object"].as_str().unwrap());
            assert_eq!(
                value["qpdf"][1][&key]["value"]["/MediaBox"],
                serde_json::json!([0, 0, 702.125, 410.5])
            );
        }
    }

    let invalid = directory.path().join("invalid-blank.pdf");
    let nan = BlankPages {
        width_points: f64::NAN,
        ..blank
    };
    assert!(matches!(
        qpdf.insert_blank_pages(&source, nan, PagePlacement::After(two), &invalid, || false),
        Err(PdfError::InvalidInput(_))
    ));
    let missing_page = PagePlacement::Before(NonZeroU32::new(5).unwrap());
    assert!(matches!(
        qpdf.insert_blank_pages(&source, blank, missing_page, &invalid, || false),
        Err(PdfError::InvalidInput(_))
    ));
    assert!(!invalid.exists());
    assert_eq!(fs::read(source)?, original);
    Ok(())
}

#[test]
#[ignore = "requires BYTECRAFT_QPDF to point to a real QPDF executable"]
fn reverses_a_contiguous_range_or_the_entire_pdf_order() -> Result<(), Box<dyn std::error::Error>> {
    let (qpdf, executable) = engine()?;
    let directory = tempfile::tempdir()?;
    let source = source(&qpdf, directory.path())?;
    let original = fs::read(&source)?;

    for (name, range, expected) in [
        ("range-reversed.pdf", Some(2..=3), [1, 3, 2, 4]),
        ("all-reversed.pdf", None, [4, 3, 2, 1]),
    ] {
        let output = directory.path().join(name);
        assert_eq!(
            qpdf.reverse_pages(&source, range.as_ref(), &output, || false)?
                .pages,
            4
        );
        for (contents, expected) in page_texts(&executable, &output)?.iter().zip(expected) {
            assert!(contents.contains(&format!("page marker {expected}")));
        }
    }

    let invalid = directory.path().join("invalid-reversal.pdf");
    assert!(matches!(
        qpdf.reverse_pages(&source, Some(&(2..=5)), &invalid, || false),
        Err(PdfError::InvalidInput(_))
    ));
    assert!(!invalid.exists());
    assert_eq!(fs::read(source)?, original);
    Ok(())
}
