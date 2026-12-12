use super::*;

pub enum ZipChange {
    Remove { path: String },
    Rename { path: String, name: String },
}

impl ZipChange {
    fn path(&self) -> &str {
        match self {
            Self::Remove { path } | Self::Rename { path, .. } => path,
        }
    }
}

pub fn edit_zip(
    source: &Path,
    destination: &Path,
    additions: &[PathBuf],
    changes: &[ZipChange],
    cancelled: impl Fn() -> bool,
) -> io::Result<CreatedArchive> {
    if additions.len() > MAX_ARCHIVE_ENTRIES || changes.len() > MAX_ARCHIVE_ENTRIES {
        return Err(invalid("Too many ZIP changes."));
    }
    if additions.is_empty() && changes.is_empty() {
        return Err(invalid("Add at least one change."));
    }
    let report = inspect_archive(source, None, false, &cancelled)?;
    if report.format != "ZIP" || report.entries.iter().any(|entry| entry.encrypted) {
        return Err(invalid("ZIP editing supports unencrypted ZIP archives."));
    }
    let entries: std::collections::HashMap<_, _> = report
        .entries
        .iter()
        .map(|entry| (entry.path.as_str(), entry.directory))
        .collect();
    let mut unique = HashSet::new();
    for change in changes {
        let path = change.path();
        if reader::checked_path(path, false)? != path
            || !entries.contains_key(path)
            || !unique.insert(path)
        {
            return Err(invalid(
                "A ZIP change refers to an unavailable or duplicate entry.",
            ));
        }
        if let ZipChange::Rename { name, .. } = change {
            check_component(name)?;
        }
    }

    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let workspace = tempfile::Builder::new()
        .prefix(".bytecraft-zip-edit-")
        .tempdir_in(parent)?;
    let unpacked = workspace.path().join("contents");
    let extraction = extract_archive(source, &unpacked, None, &cancelled)?;
    let mut ordered: Vec<_> = changes.iter().collect();
    // Descendant changes use original paths. Apply them before changing the parent.
    ordered.sort_by_key(|change| std::cmp::Reverse(change.path().matches('/').count()));
    for change in ordered {
        ensure_running(&cancelled)?;
        let path = unpacked.join(change.path());
        match change {
            ZipChange::Remove { .. } if path.is_dir() => fs::remove_dir_all(path)?,
            ZipChange::Remove { .. } => fs::remove_file(path)?,
            ZipChange::Rename { name, .. } => {
                let target = path.with_file_name(name);
                if target == path {
                    continue;
                }
                match fs::symlink_metadata(&target) {
                    Ok(_) => return Err(invalid(format!("An entry named {name} already exists."))),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
                fs::rename(path, target)?;
            }
        }
    }

    let mut paths: Vec<_> = fs::read_dir(&unpacked)?
        .map(|item| item.map(|entry| entry.path()))
        .collect::<io::Result<_>>()?;
    for addition in additions {
        let metadata = fs::symlink_metadata(addition)?;
        if is_link(&metadata) || !metadata.is_file() {
            return Err(invalid(
                "Only regular files can be added to an existing ZIP.",
            ));
        }
        // New inputs go at the archive root. The writer checks duplicate names and sizes.
        paths.push(addition.clone());
    }
    paths.sort_unstable();
    let mut result =
        create_archive_from_paths(&paths, destination, ArchiveFormat::Zip, None, &cancelled)?;
    result.input_bytes = extraction.input_bytes;
    Ok(result)
}
