use super::{Interaction, PdfJobs, SavedOutput, lock_error};
use bytecraft_core::archive::{ArchiveFormat, MAX_ARCHIVE_ENTRIES, create_archive};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
pub struct ArchiveJobs {
    paths: Mutex<Vec<PathBuf>>,
    cancel: Mutex<Option<Arc<AtomicBool>>>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveSelection {
    Files,
    Folder,
    Drop,
}

#[derive(Serialize)]
pub struct ArchiveSource {
    name: String,
    directory: bool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputFormat {
    Zip,
    Tar,
    TarGz,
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
    })
}

#[tauri::command]
pub async fn select_archive_sources(
    app: AppHandle,
    selection: ArchiveSelection,
) -> Result<Option<Vec<ArchiveSource>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let dialog = app.dialog().file();
        let paths = match selection {
            ArchiveSelection::Drop => workspace
                .dropped
                .lock()
                .map_err(lock_error)?
                .take()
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
        let mut selected = state.paths.lock().map_err(lock_error)?;
        let mut next = selected.clone();
        for path in paths {
            if !next.contains(&path) {
                next.push(path);
            }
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

#[tauri::command]
pub fn clear_archive_sources(
    workspace: State<'_, PdfJobs>,
    jobs: State<'_, ArchiveJobs>,
) -> Result<(), String> {
    let _interaction = Interaction::acquire(&workspace.interaction)?;
    jobs.paths.lock().map_err(lock_error)?.clear();
    Ok(())
}

#[tauri::command]
pub fn archive_sources(jobs: State<'_, ArchiveJobs>) -> Result<Vec<ArchiveSource>, String> {
    jobs.paths
        .lock()
        .map_err(lock_error)?
        .iter()
        .map(|path| source(path))
        .collect()
}

#[tauri::command]
pub async fn run_archive_create(
    app: AppHandle,
    format: OutputFormat,
) -> Result<Option<ArchiveResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<ArchiveJobs>();
        let paths = jobs.paths.lock().map_err(lock_error)?.clone();
        if paths.is_empty() {
            return Err("Add files or folders first.".into());
        }
        let format = match format {
            OutputFormat::Zip => ArchiveFormat::Zip,
            OutputFormat::Tar => ArchiveFormat::Tar,
            OutputFormat::TarGz => ArchiveFormat::TarGz,
        };
        let suffix = format.suffix();
        let dialog = app
            .dialog()
            .file()
            .set_title("Save archive")
            .set_file_name(format!("archive.{suffix}"));
        // Some native dialogs only support a single extension in a filter.
        let dialog = if matches!(format, ArchiveFormat::TarGz) {
            dialog
        } else {
            dialog.add_filter("Archive", &[suffix])
        };
        let Some(target) = dialog.blocking_save_file() else {
            return Ok(None);
        };
        let target = target.into_path().map_err(|error| error.to_string())?;
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
        let result = create_archive(&paths, &target, format, || cancel.load(Ordering::Acquire));
        *jobs.cancel.lock().map_err(lock_error)? = None;
        let result = result.map_err(|error| error.to_string())?;
        *workspace.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
            path: result.path.clone(),
            extension: Some(if suffix == "tar.gz" { "gz" } else { suffix }),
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
