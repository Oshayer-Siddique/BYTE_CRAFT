use bytecraft_core::archive::{ArchiveFormat, create_archive};
use std::fs;

#[test]
fn saves_verified_archive_copies_with_nested_files_and_empty_folders() {
    let staging = tempfile::tempdir().unwrap();
    let root = staging.path().join("Project & notes");
    fs::create_dir_all(root.join("empty folder")).unwrap();
    let text = root.join("বাংলা.txt");
    fs::write(&text, b"An example input\n".repeat(4096)).unwrap();
    let empty = staging.path().join("empty.txt");
    fs::write(&empty, []).unwrap();

    for format in [ArchiveFormat::Zip, ArchiveFormat::Tar, ArchiveFormat::TarGz] {
        let output = staging.path().join(format!("project.{}", format.suffix()));
        let result =
            create_archive(&[root.clone(), empty.clone()], &output, format, || false).unwrap();
        assert_eq!(result.entries, 4);
        assert_eq!(result.input_bytes, fs::metadata(&text).unwrap().len());
        assert_eq!(result.output_bytes, fs::metadata(&output).unwrap().len());
        let already_saved = fs::read(&output).unwrap();
        assert!(create_archive(std::slice::from_ref(&root), &output, format, || false).is_err());
        assert_eq!(already_saved, fs::read(&output).unwrap());
        assert_eq!(fs::read(&text).unwrap(), b"An example input\n".repeat(4096));
    }
}

#[test]
fn rejects_duplicate_names_and_cancelled_jobs_without_publishing() {
    let staging = tempfile::tempdir().unwrap();
    let input = staging.path().join("one.txt");
    fs::write(&input, "one").unwrap();
    let output = staging.path().join("test.zip");
    assert!(
        create_archive(
            &[input.clone(), input.clone()],
            &output,
            ArchiveFormat::Zip,
            || false
        )
        .is_err()
    );
    assert!(create_archive(&[input], &output, ArchiveFormat::Zip, || true).is_err());
    assert!(!output.exists());
}

#[cfg(unix)]
#[test]
fn rejects_symbolic_links_in_selected_folders() {
    let staging = tempfile::tempdir().unwrap();
    let folder = staging.path().join("folder");
    fs::create_dir(&folder).unwrap();
    std::os::unix::fs::symlink(staging.path(), folder.join("link")).unwrap();
    let output = staging.path().join("test.tar");
    assert!(create_archive(&[folder], &output, ArchiveFormat::Tar, || false).is_err());
    assert!(!output.exists());
}
