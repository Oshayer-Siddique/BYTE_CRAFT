use super::{Interaction, PdfJobs, SavedOutput, lock_error};
use bytecraft_core::archive::{
    ArchiveFormat, MAX_ARCHIVE_ENTRIES, MAX_BATCH_ARCHIVES, convert_archive, create_archive,
    create_protected_archive, extract_archive, extract_batch, inspect_archive,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
pub struct ArchiveJobs {
    contents: Mutex<Vec<PathBuf>>,
    archive: Mutex<Vec<PathBuf>>,
    batch: Mutex<Vec<PathBuf>>,
    edit_additions: Mutex<Vec<PathBuf>>,
    saved_archive: Mutex<Option<PathBuf>>,
    cancel: Mutex<Option<Arc<AtomicBool>>>,
}

impl ArchiveJobs {
    fn selection(&self, single_archive: bool, batch: bool) -> &Mutex<Vec<PathBuf>> {
        if batch {
            &self.batch
        } else if single_archive {
            &self.archive
        } else {
            &self.contents
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveSelection {
    Files,
    Archive,
    Folder,
    Drop,
}

#[derive(Serialize)]
pub struct ArchiveSource {
    name: String,
    directory: bool,
    bytes: Option<u64>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputFormat {
    Zip,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
    SevenZip,
}

#[derive(Serialize)]
pub struct ArchiveResult {
    path: String,
    entries: usize,
    input_bytes: u64,
    output_bytes: u64,
}

fn source(path: &Path) -> Result<ArchiveSource, String> {
    let metadata = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    if metadata.is_symlink() || !(metadata.is_file() || metadata.is_dir()) {
        return Err("Choose regular files or folders.".into());
    }
    let name = path.file_name().ok_or("Choose a named file or folder.")?;
    Ok(ArchiveSource {
        name: name.to_string_lossy().into_owned(),
        directory: metadata.is_dir(),
        bytes: metadata.is_file().then_some(metadata.len()),
    })
}

#[tauri::command]
pub async fn select_archive_sources(
    app: AppHandle,
    selection: ArchiveSelection,
    single_archive: Option<bool>,
    batch: Option<bool>,
) -> Result<Option<Vec<ArchiveSource>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let dialog = app.dialog().file();
        let batch = batch.unwrap_or_default();
        let paths = match selection {
            ArchiveSelection::Drop => workspace
                .dropped
                .lock()
                .map_err(lock_error)?
                .take()
                .transpose()?,
            ArchiveSelection::Archive if batch => dialog
                .set_title("Choose archives for batch extraction")
                .blocking_pick_files()
                .map(|files| {
                    files
                        .into_iter()
                        .map(|file| file.into_path().map_err(|error| error.to_string()))
                        .collect()
                })
                .transpose()?,
            ArchiveSelection::Archive => dialog
                .set_title("Choose archive")
                .blocking_pick_file()
                .map(|file| {
                    file.into_path()
                        .map(|path| vec![path])
                        .map_err(|error| error.to_string())
                })
                .transpose()?,
            ArchiveSelection::Files => dialog
                .set_title("Add files to the archive")
                .blocking_pick_files()
                .map(|files| {
                    files
                        .into_iter()
                        .map(|file| file.into_path().map_err(|error| error.to_string()))
                        .collect()
                })
                .transpose()?,
            ArchiveSelection::Folder => dialog
                .set_title("Add a folder to the archive")
                .blocking_pick_folder()
                .map(|folder| {
                    folder
                        .into_path()
                        .map(|path| vec![path])
                        .map_err(|error| error.to_string())
                })
                .transpose()?,
        };
        let Some(paths) = paths else { return Ok(None) };
        let state = app.state::<ArchiveJobs>();
        let mut selected = state
            .selection(single_archive.unwrap_or_default(), batch)
            .lock()
            .map_err(lock_error)?;
        if batch {
            for path in &paths {
                if source(path)?.directory {
                    return Err("Batch extraction accepts archive files.".into());
                }
            }
        }
        let mut next = if single_archive == Some(true) && !batch {
            if paths.len() != 1 || source(&paths[0])?.directory {
                return Err("Choose one archive file.".into());
            }
            Vec::new()
        } else {
            selected.clone()
        };
        for path in paths {
            if !next.contains(&path) {
                next.push(path);
            }
        }
        if batch && next.len() > MAX_BATCH_ARCHIVES {
            return Err("Choose up to 32 archives.".into());
        }
        if next.len() > MAX_ARCHIVE_ENTRIES {
            return Err("Choose up to 4,096 files and folders.".into());
        }
        let entries = next
            .iter()
            .map(|path| source(path))
            .collect::<Result<_, _>>()?;
        *selected = next;
        Ok(Some(entries))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn sources(paths: &[PathBuf]) -> Result<Vec<ArchiveSource>, String> {
    paths.iter().map(|path| source(path)).collect()
}

#[tauri::command]
pub fn remove_archive_sources(
    workspace: State<'_, PdfJobs>,
    jobs: State<'_, ArchiveJobs>,
    single_archive: bool,
    index: Option<usize>,
    batch: Option<bool>,
) -> Result<Vec<ArchiveSource>, String> {
    let _interaction = Interaction::acquire(&workspace.interaction)?;
    let mut paths = jobs
        .selection(single_archive, batch.unwrap_or_default())
        .lock()
        .map_err(lock_error)?;
    let mut next = paths.clone();
    if let Some(index) = index {
        if index >= next.len() {
            return Err("That item is no longer selected.".into());
        }
        next.remove(index);
    } else {
        next.clear();
    }
    let entries = sources(&next)?;
    *paths = next;
    Ok(entries)
}

#[tauri::command]
pub fn archive_sources(
    jobs: State<'_, ArchiveJobs>,
    single_archive: Option<bool>,
    batch: Option<bool>,
) -> Result<Vec<ArchiveSource>, String> {
    let paths = jobs
        .selection(
            single_archive.unwrap_or_default(),
            batch.unwrap_or_default(),
        )
        .lock()
        .map_err(lock_error)?;
    sources(&paths)
}

#[tauri::command]
pub fn use_saved_archive(
    workspace: State<'_, PdfJobs>,
    jobs: State<'_, ArchiveJobs>,
) -> Result<Vec<ArchiveSource>, String> {
    let _interaction = Interaction::acquire(&workspace.interaction)?;
    let path = jobs
        .saved_archive
        .lock()
        .map_err(lock_error)?
        .clone()
        .ok_or("Save an archive before opening it in Archive Studio.")?;
    let entry = source(&path)?;
    if entry.directory {
        return Err("The saved archive is no longer a file.".into());
    }
    *jobs.archive.lock().map_err(lock_error)? = vec![path];
    Ok(vec![entry])
}

#[tauri::command]
pub async fn run_archive_create(
    app: AppHandle,
    format: OutputFormat,
    convert_password: Option<String>,
    protect_password: Option<String>,
) -> Result<Option<ArchiveResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<ArchiveJobs>();
        let paths = jobs
            .selection(convert_password.is_some(), false)
            .lock()
            .map_err(lock_error)?
            .clone();
        if paths.is_empty() {
            return Err("Add files or folders first.".into());
        }
        let format = match format {
            OutputFormat::Zip => ArchiveFormat::Zip,
            OutputFormat::Tar => ArchiveFormat::Tar,
            OutputFormat::TarGz => ArchiveFormat::TarGz,
            OutputFormat::TarBz2 => ArchiveFormat::TarBz2,
            OutputFormat::TarXz => ArchiveFormat::TarXz,
            OutputFormat::TarZst => ArchiveFormat::TarZst,
            OutputFormat::SevenZip => ArchiveFormat::SevenZip,
        };
        let suffix = format.suffix();
        let dialog = app
            .dialog()
            .file()
            .set_title("Save archive")
            .set_file_name(format!("archive.{suffix}"));
        let Some(target) = dialog.blocking_save_file() else {
            return Ok(None);
        };
        let mut target = target.into_path().map_err(|error| error.to_string())?;
        if target.extension().is_none() {
            target.set_extension(suffix);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
        let cancelled = || cancel.load(Ordering::Acquire);
        let result = if let Some(password) = convert_password {
            if let [source] = paths.as_slice() {
                convert_archive(
                    source,
                    &target,
                    format,
                    (!password.is_empty()).then_some(password.as_str()),
                    cancelled,
                )
            } else {
                Err(std::io::Error::other("Choose one archive to convert."))
            }
        } else if let Some(password) = protect_password {
            create_protected_archive(&paths, &target, format, &password, cancelled)
        } else {
            create_archive(&paths, &target, format, cancelled)
        };
        *jobs.cancel.lock().map_err(lock_error)? = None;
        let result = result.map_err(|error| error.to_string())?;
        *jobs.saved_archive.lock().map_err(lock_error)? = Some(result.path.clone());
        *workspace.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
            path: result.path.clone(),
            extension: Some(suffix.rsplit('.').next().expect("format has a suffix")),
        });
        Ok(Some(ArchiveResult {
            path: result.path.to_string_lossy().into_owned(),
            entries: result.entries,
            input_bytes: result.input_bytes,
            output_bytes: result.output_bytes,
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn run_archive_extract(
    app: AppHandle,
    password: Option<String>,
) -> Result<Option<ArchiveResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<ArchiveJobs>();
        let paths = jobs.archive.lock().map_err(lock_error)?.clone();
        let [path] = paths.as_slice() else {
            return Err("Choose one archive file.".into());
        };
        let Some(folder) = app
            .dialog()
            .file()
            .set_title("Choose where to extract")
            .set_directory(path.parent().unwrap_or(path))
            .blocking_pick_folder()
        else {
            return Ok(None);
        };
        let folder = folder.into_path().map_err(|error| error.to_string())?;
        let mut name = path
            .file_stem()
            .ok_or("The archive needs a file name.")?
            .to_os_string();
        name.push("-files");
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
        let result = extract_archive(path, &folder.join(name), password.as_deref(), || {
            cancel.load(Ordering::Acquire)
        });
        *jobs.cancel.lock().map_err(lock_error)? = None;
        let result = result.map_err(|error| error.to_string())?;
        *workspace.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
            path: result.path.clone(),
            extension: None,
        });
        Ok(Some(ArchiveResult {
            path: result.path.to_string_lossy().into_owned(),
            entries: result.entries,
            input_bytes: result.input_bytes,
            output_bytes: result.output_bytes,
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn cancel_archive_create(jobs: State<'_, ArchiveJobs>) -> Result<bool, String> {
    let cancel = jobs.cancel.lock().map_err(lock_error)?;
    if let Some(cancel) = cancel.as_ref() {
        cancel.store(true, Ordering::Release);
    }
    Ok(cancel.is_some())
}

#[derive(Serialize)]
pub struct InspectResult {
    format: &'static str,
    input_bytes: u64,
    checked: bool,
    entries: Vec<InspectEntry>,
}

#[derive(Serialize)]
struct InspectEntry {
    path: String,
    directory: bool,
    bytes: Option<u64>,
    compressed_bytes: Option<u64>,
    modified: Option<String>,
    method: String,
    encrypted: bool,
}

#[tauri::command]
pub async fn run_archive_inspect(
    app: AppHandle,
    password: Option<String>,
    integrity: bool,
) -> Result<InspectResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<ArchiveJobs>();
        let paths = jobs.archive.lock().map_err(lock_error)?.clone();
        let [source] = paths.as_slice() else {
            return Err("Choose one archive file.".into());
        };
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
        let report = inspect_archive(source, password.as_deref(), integrity, || {
            cancel.load(Ordering::Acquire)
        });
        *jobs.cancel.lock().map_err(lock_error)? = None;
        let report = report.map_err(|error| error.to_string())?;
        Ok(InspectResult {
            format: report.format,
            input_bytes: report.input_bytes,
            checked: integrity,
            entries: report
                .entries
                .into_iter()
                .map(|entry| InspectEntry {
                    path: entry.path,
                    directory: entry.directory,
                    bytes: entry.bytes,
                    compressed_bytes: entry.compressed_bytes,
                    modified: entry.modified,
                    method: entry.method,
                    encrypted: entry.encrypted,
                })
                .collect(),
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ArchivePreview {
    Text {
        text: String,
    },
    Image {
        png: String,
        width: u32,
        height: u32,
    },
}

#[tauri::command]
pub async fn run_archive_preview(
    app: AppHandle,
    path: String,
    password: Option<String>,
) -> Result<ArchivePreview, String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use bytecraft_core::archive::{EntryPreview, preview_entry};
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<ArchiveJobs>();
        let paths = jobs.archive.lock().map_err(lock_error)?.clone();
        let [source] = paths.as_slice() else {
            return Err("Choose one archive file.".into());
        };
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
        let preview = preview_entry(source, &path, password.as_deref(), || {
            cancel.load(Ordering::Acquire)
        });
        *jobs.cancel.lock().map_err(lock_error)? = None;
        Ok(match preview.map_err(|error| error.to_string())? {
            EntryPreview::Text(text) => ArchivePreview::Text { text },
            EntryPreview::Image(image) => ArchivePreview::Image {
                png: STANDARD.encode(image.png),
                width: image.width,
                height: image.height,
            },
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Clone, Serialize)]
struct ArchiveBatchProgress<'a> {
    completed: usize,
    total: usize,
    name: &'a str,
}

#[derive(Serialize)]
pub struct ArchiveBatchResult {
    destination: String,
    total: usize,
    items: Vec<ArchiveBatchItem>,
}

#[derive(Serialize)]
struct ArchiveBatchItem {
    name: String,
    path: Option<String>,
    error: Option<String>,
}

#[tauri::command]
pub async fn run_archive_batch(
    app: AppHandle,
    password: Option<String>,
) -> Result<Option<ArchiveBatchResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<ArchiveJobs>();
        let paths = jobs.batch.lock().map_err(lock_error)?.clone();
        let Some(first) = paths.first() else {
            return Err("Choose archives for batch extraction.".into());
        };
        let Some(folder) = app
            .dialog()
            .file()
            .set_title("Choose a destination for all archives")
            .set_directory(first.parent().unwrap_or(first))
            .blocking_pick_folder()
        else {
            return Ok(None);
        };
        let destination = folder
            .into_path()
            .map_err(|error| error.to_string())?
            .canonicalize()
            .map_err(|error| error.to_string())?;
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
        let items = extract_batch(
            &paths,
            &destination,
            password.as_deref(),
            || cancel.load(Ordering::Acquire),
            |completed, total, name| {
                let _ = app.emit_to(
                    "main",
                    "archive-batch-progress",
                    ArchiveBatchProgress {
                        completed,
                        total,
                        name,
                    },
                );
            },
        );
        *jobs.cancel.lock().map_err(lock_error)? = None;
        let items = items.map_err(|error| error.to_string())?;
        *workspace.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
            path: destination.clone(),
            extension: None,
        });
        Ok(Some(ArchiveBatchResult {
            destination: destination.to_string_lossy().into_owned(),
            total: paths.len(),
            items: items
                .into_iter()
                .map(|item| match item.result {
                    Ok(result) => ArchiveBatchItem {
                        name: item.name,
                        path: Some(result.path.to_string_lossy().into_owned()),
                        error: None,
                    },
                    Err(error) => ArchiveBatchItem {
                        name: item.name,
                        path: None,
                        error: Some(error.to_string()),
                    },
                })
                .collect(),
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ArchiveEdit {
    Remove { path: String },
    Rename { path: String, name: String },
}

#[tauri::command]
pub async fn select_zip_additions(app: AppHandle) -> Result<Option<Vec<ArchiveSource>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let Some(files) = app
            .dialog()
            .file()
            .set_title("Add files to ZIP")
            .blocking_pick_files()
        else {
            return Ok(None);
        };
        let jobs = app.state::<ArchiveJobs>();
        let mut selected = jobs.edit_additions.lock().map_err(lock_error)?;
        let mut next = selected.clone();
        for file in files {
            let path = file.into_path().map_err(|error| error.to_string())?;
            if !next.contains(&path) {
                if next.len() == MAX_ARCHIVE_ENTRIES {
                    return Err("Choose up to 4,096 files.".into());
                }
                next.push(path);
            }
        }
        let entries = sources(&next)?;
        *selected = next;
        Ok(Some(entries))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn remove_zip_additions(
    workspace: State<'_, PdfJobs>,
    jobs: State<'_, ArchiveJobs>,
    index: Option<usize>,
) -> Result<Vec<ArchiveSource>, String> {
    let _interaction = Interaction::acquire(&workspace.interaction)?;
    let mut selected = jobs.edit_additions.lock().map_err(lock_error)?;
    let mut next = selected.clone();
    if let Some(index) = index {
        if index >= next.len() {
            return Err("That file is no longer selected.".into());
        }
        next.remove(index);
    } else {
        next.clear();
    }
    let entries = sources(&next)?;
    *selected = next;
    Ok(entries)
}

#[tauri::command]
pub async fn run_zip_edit(
    app: AppHandle,
    changes: Vec<ArchiveEdit>,
) -> Result<Option<ArchiveResult>, String> {
    use bytecraft_core::archive::{ZipChange, edit_zip};
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<ArchiveJobs>();
        let paths = jobs.archive.lock().map_err(lock_error)?.clone();
        let [archive] = paths.as_slice() else {
            return Err("Choose one ZIP file.".into());
        };
        let additions = jobs.edit_additions.lock().map_err(lock_error)?.clone();
        if changes.is_empty() && additions.is_empty() {
            return Err("Add at least one change.".into());
        }
        let changes = changes
            .into_iter()
            .map(|change| match change {
                ArchiveEdit::Remove { path } => ZipChange::Remove { path },
                ArchiveEdit::Rename { path, name } => ZipChange::Rename { path, name },
            })
            .collect::<Vec<_>>();
        let stem = archive.file_stem().unwrap_or_default().to_string_lossy();
        let Some(target) = app
            .dialog()
            .file()
            .set_title("Save updated ZIP")
            .set_file_name(format!("{stem}-edited.zip"))
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let mut target = target.into_path().map_err(|error| error.to_string())?;
        if target.extension().is_none() {
            target.set_extension("zip");
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
        let edited = edit_zip(archive, &target, &additions, &changes, || {
            cancel.load(Ordering::Acquire)
        });
        *jobs.cancel.lock().map_err(lock_error)? = None;
        let edited = edited.map_err(|error| error.to_string())?;
        *jobs.edit_additions.lock().map_err(lock_error)? = Vec::new();
        *jobs.saved_archive.lock().map_err(lock_error)? = Some(edited.path.clone());
        *workspace.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
            path: edited.path.clone(),
            extension: Some("zip"),
        });
        Ok(Some(ArchiveResult {
            path: edited.path.to_string_lossy().into_owned(),
            entries: edited.entries,
            input_bytes: edited.input_bytes,
            output_bytes: edited.output_bytes,
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}
