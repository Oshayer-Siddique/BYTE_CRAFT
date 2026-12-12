use bytecraft_core::archive::{ArchiveFormat, convert_archive, create_archive, extract_archive};
use std::{fs, io::Write};

#[test]
fn extracts_nested_files_and_standalone_compressed_streams() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("folder");
    fs::create_dir(&dir).unwrap();
    let contents = b"Archive fixture\n".repeat(2048);
    fs::write(dir.join("file.txt"), &contents).unwrap();
    for format in [
        ArchiveFormat::Zip,
        ArchiveFormat::SevenZip,
        ArchiveFormat::Tar,
        ArchiveFormat::TarGz,
        ArchiveFormat::TarBz2,
        ArchiveFormat::TarXz,
        ArchiveFormat::TarZst,
    ] {
        let archive = root.path().join(format!("input.{}", format.suffix()));
        let output = root.path().join(format!("output-{}", format.suffix()));
        create_archive(std::slice::from_ref(&dir), &archive, format, || false).unwrap();
        let result = extract_archive(&archive, &output, None, || false).unwrap();
        assert_eq!(result.entries, 2);
        assert_eq!(fs::read(output.join("folder/file.txt")).unwrap(), contents);
        assert!(extract_archive(&archive, &output, None, || false).is_err());
    }

    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gzip.write_all(&contents).unwrap();
    let mut bzip = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
    bzip.write_all(&contents).unwrap();
    let mut xz = xz2::write::XzEncoder::new(Vec::new(), 1);
    xz.write_all(&contents).unwrap();
    let streams = [
        ("gz", gzip.finish().unwrap()),
        ("bz2", bzip.finish().unwrap()),
        ("xz", xz.finish().unwrap()),
        (
            "zst",
            zstd::stream::encode_all(contents.as_slice(), 1).unwrap(),
        ),
    ];
    for (extension, bytes) in streams {
        let stream = root.path().join(format!("raw.txt.{extension}"));
        fs::write(&stream, bytes).unwrap();
        let output = root.path().join(format!("stream-{extension}"));
        extract_archive(&stream, &output, None, || false).unwrap();
        assert_eq!(fs::read(output.join("raw.txt")).unwrap(), contents);
        let cancelled = root.path().join("cancelled");
        assert!(extract_archive(&stream, &cancelled, None, || true).is_err());
        assert!(!cancelled.exists());
    }
}

#[test]
fn converts_without_changing_the_original() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("note.txt");
    fs::write(&source, b"Convert this file").unwrap();
    let input = root.path().join("input.zip");
    create_archive(&[source], &input, ArchiveFormat::Zip, || false).unwrap();
    let original = fs::read(&input).unwrap();
    let output = root.path().join("output.7z");
    convert_archive(&input, &output, ArchiveFormat::SevenZip, None, || false).unwrap();
    let extracted = root.path().join("result");
    extract_archive(&output, &extracted, None, || false).unwrap();
    assert_eq!(
        fs::read(extracted.join("note.txt")).unwrap(),
        b"Convert this file"
    );
    assert_eq!(fs::read(&input).unwrap(), original);
}

#[test]
fn encrypts_zip_and_7z_with_aes_and_rejects_a_wrong_password() {
    use bytecraft_core::archive::create_protected_archive;
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("secret.txt");
    fs::write(&source, b"private file contents").unwrap();
    for format in [ArchiveFormat::Zip, ArchiveFormat::SevenZip] {
        let archive = root.path().join(format!("protected.{}", format.suffix()));
        create_protected_archive(
            std::slice::from_ref(&source),
            &archive,
            format,
            "a long password",
            || false,
        )
        .unwrap();
        let output = root.path().join(format!("unpacked-{}", format.suffix()));
        assert!(extract_archive(&archive, &output, Some("wrong password"), || false).is_err());
        assert!(!output.exists());
        extract_archive(&archive, &output, Some("a long password"), || false).unwrap();
        assert_eq!(
            fs::read(output.join("secret.txt")).unwrap(),
            b"private file contents"
        );
    }
}

#[test]
fn lists_encrypted_metadata_and_tests_integrity_without_extraction() {
    use bytecraft_core::archive::{create_protected_archive, inspect_archive};
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("note.txt");
    fs::write(&source, b"archive metadata").unwrap();
    let archive = root.path().join("notes.zip");
    create_protected_archive(
        &[source],
        &archive,
        ArchiveFormat::Zip,
        "another password",
        || false,
    )
    .unwrap();
    let report = inspect_archive(&archive, None, false, || false).unwrap();
    assert_eq!(report.entries[0].path, "note.txt");
    assert!(report.entries[0].encrypted);
    assert!(inspect_archive(&archive, Some("wrong password"), true, || false).is_err());
    assert!(inspect_archive(&archive, Some("another password"), true, || false).is_ok());
}
