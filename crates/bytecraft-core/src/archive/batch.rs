use super::*;

pub const MAX_BATCH_ARCHIVES: usize = 32;
const MAX_BATCH_OUTPUT_BYTES: u64 = 8 * 1024 * 1024 * 1024;

pub struct BatchItem {
    pub name: String,
    pub result: io::Result<CreatedArchive>,
}

fn available_folder(parent: &Path, path: &Path) -> io::Result<PathBuf> {
    // Use a full filename so archives such as notes.zip and notes.tar keep distinct folders.
    let name = portable_name(path)?;
    for index in 1..=MAX_BATCH_ARCHIVES + 1 {
        let suffix = if index == 1 {
            "-files".into()
        } else {
            format!("-files-{index}")
        };
        let name_end = 255 - suffix.len();
        let name_end = name.floor_char_boundary(name_end.min(name.len()));
        let candidate = parent.join(format!("{}{suffix}", &name[..name_end]));
        match fs::symlink_metadata(&candidate) {
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(candidate),
            Err(error) => return Err(error),
        }
    }
    Err(invalid(
        "No unused output folder name is available for this archive.",
    ))
}

pub fn extract_batch(
    paths: &[PathBuf],
    destination: &Path,
    password: Option<&str>,
    cancelled: impl Fn() -> bool,
    mut progress: impl FnMut(usize, usize, &str),
) -> io::Result<Vec<BatchItem>> {
    if !(1..=MAX_BATCH_ARCHIVES).contains(&paths.len()) || !destination.is_dir() {
        return Err(invalid(
            "Choose between 1 and 32 archives and a destination folder.",
        ));
    }
    let mut items = Vec::new();
    let mut remaining = MAX_BATCH_OUTPUT_BYTES;
    for path in paths {
        if cancelled() {
            break;
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        progress(items.len(), paths.len(), &name);
        let result = available_folder(destination, path).and_then(|output| {
            reader::extract_with_budget(
                path,
                &output,
                password,
                remaining.min(MAX_SOURCE_BYTES),
                &cancelled,
            )
        });
        if let Ok(saved) = &result {
            remaining -= saved.output_bytes;
        } else if cancelled() {
            break;
        }
        items.push(BatchItem { name, result });
    }
    Ok(items)
}
