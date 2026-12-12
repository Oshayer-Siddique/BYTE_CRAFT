use bytecraft_core::archive::{ArchiveFormat, convert_archive, create_archive, extract_archive};
use std::{fs, io::Write};

#[test]
fn extracts_nested_files_and_standalone_compressed_streams() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("folder");
    fs::create_dir(&dir).unwrap();
    let contents = b"Archive fixture\n".repeat(2048);
    fs::write(dir.join("file.txt"), &contents).unwrap();
    for format in [ArchiveFormat::Zip, ArchiveFormat::Tar, ArchiveFormat::TarGz] {
        let archive = root.path().join(format!("input.{}", format.suffix()));
        let output = root.path().join(format!("output-{}", format.suffix()));
        create_archive(std::slice::from_ref(&dir), &archive, format, || false).unwrap();
        let result = extract_archive(&archive, &output, None, || false).unwrap();
        assert_eq!(result.entries, 2);
        assert_eq!(fs::read(output.join("folder/file.txt")).unwrap(), contents);
        assert!(extract_archive(&archive, &output, None, || false).is_err());
    }

    let stream = root.path().join("raw.txt.gz");
    let mut writer = flate2::write::GzEncoder::new(
        fs::File::create(&stream).unwrap(),
        flate2::Compression::fast(),
    );
    writer.write_all(&contents).unwrap();
    writer.finish().unwrap();
    let output = root.path().join("stream");
    extract_archive(&stream, &output, None, || false).unwrap();
    assert_eq!(fs::read(output.join("raw.txt")).unwrap(), contents);
    assert!(extract_archive(&stream, &root.path().join("cancelled"), None, || true).is_err());
    assert!(!root.path().join("cancelled").exists());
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
