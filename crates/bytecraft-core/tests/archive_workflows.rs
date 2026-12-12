use bytecraft_core::archive::{ArchiveFormat, create_archive, extract_archive};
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
