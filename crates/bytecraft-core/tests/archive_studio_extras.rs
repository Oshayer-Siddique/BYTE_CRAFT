use bytecraft_core::archive::{
    ArchiveFormat, EntryPreview, ZipChange, create_archive, edit_zip, extract_archive,
    extract_batch, preview_entry,
};
use std::fs;

#[test]
fn previews_text_and_a_real_png_without_publishing_files() {
    let root = tempfile::tempdir().unwrap();
    let notes = root.path().join("notes.txt");
    fs::write(&notes, "<example>literal UTF-8</example>").unwrap();
    let photo = root.path().join("photo.png");
    image::RgbImage::from_pixel(16, 12, image::Rgb([240, 50, 20]))
        .save(&photo)
        .unwrap();
    let archive = root.path().join("input.zip");
    create_archive(&[notes, photo], &archive, ArchiveFormat::Zip, || false).unwrap();
    match preview_entry(&archive, "notes.txt", None, || false).unwrap() {
        EntryPreview::Text(text) => assert_eq!(text, "<example>literal UTF-8</example>"),
        EntryPreview::Image(_) => panic!("Expected text"),
    }
    match preview_entry(&archive, "photo.png", None, || false).unwrap() {
        EntryPreview::Image(preview) => {
            assert_eq!((preview.width, preview.height), (16, 12));
            assert!(preview.png.starts_with(b"\x89PNG"));
        }
        EntryPreview::Text(_) => panic!("Expected image"),
    }
    assert!(preview_entry(&archive, "missing.txt", None, || false).is_err());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 3);
}

#[test]
fn continues_batch_after_failure_and_preserves_an_existing_destination() {
    let root = tempfile::tempdir().unwrap();
    let note = root.path().join("note.txt");
    fs::write(&note, b"text").unwrap();
    let zip = root.path().join("data.zip");
    let bad = root.path().join("broken.zip");
    let tar = root.path().join("data.tar");
    fs::write(&bad, b"invalid archive").unwrap();
    create_archive(
        std::slice::from_ref(&note),
        &zip,
        ArchiveFormat::Zip,
        || false,
    )
    .unwrap();
    create_archive(&[note], &tar, ArchiveFormat::Tar, || false).unwrap();
    let existing = root.path().join("data.zip-files");
    fs::create_dir(&existing).unwrap();
    fs::write(existing.join("keep.txt"), b"original").unwrap();
    let mut progress = Vec::new();
    let items = extract_batch(
        &[zip, bad, tar],
        root.path(),
        None,
        || false,
        |done, total, _| progress.push((done, total)),
    )
    .unwrap();
    assert_eq!(progress, [(0, 3), (1, 3), (2, 3)]);
    assert!(items[0].result.is_ok() && items[1].result.is_err() && items[2].result.is_ok());
    assert_eq!(fs::read(existing.join("keep.txt")).unwrap(), b"original");
    assert_eq!(
        fs::read(root.path().join("data.zip-files-2/note.txt")).unwrap(),
        b"text"
    );
    assert_eq!(
        fs::read(root.path().join("data.tar-files/note.txt")).unwrap(),
        b"text"
    );
    assert!(!root.path().join("broken.zip-files").exists());
}

#[test]
fn adds_removes_and_renames_in_a_new_zip_copy() {
    let root = tempfile::tempdir().unwrap();
    let old = root.path().join("old.txt");
    let discard = root.path().join("discard.txt");
    let addition = root.path().join("extra.txt");
    fs::write(&old, b"rename me").unwrap();
    fs::write(&discard, b"remove me").unwrap();
    fs::write(&addition, b"add me").unwrap();
    let input = root.path().join("input.zip");
    create_archive(&[old, discard], &input, ArchiveFormat::Zip, || false).unwrap();
    let original = fs::read(&input).unwrap();
    let output = root.path().join("updated.zip");
    edit_zip(
        &input,
        &output,
        &[addition],
        &[
            ZipChange::Rename {
                path: "old.txt".into(),
                name: "new.txt".into(),
            },
            ZipChange::Remove {
                path: "discard.txt".into(),
            },
        ],
        || false,
    )
    .unwrap();
    let unpacked = root.path().join("unpacked");
    extract_archive(&output, &unpacked, None, || false).unwrap();
    assert_eq!(fs::read(unpacked.join("new.txt")).unwrap(), b"rename me");
    assert_eq!(fs::read(unpacked.join("extra.txt")).unwrap(), b"add me");
    assert!(!unpacked.join("discard.txt").exists());
    assert_eq!(fs::read(&input).unwrap(), original);
}
