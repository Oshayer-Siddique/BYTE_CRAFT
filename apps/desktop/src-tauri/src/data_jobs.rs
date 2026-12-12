use super::{Interaction, PdfJobs, lock_error};
use bytecraft_core::data::{Algorithm, checksum};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
pub struct DataJobs {
    path: Mutex<Option<PathBuf>>,
    cancel: Mutex<Option<Arc<AtomicBool>>>,
}

#[derive(Serialize)]
pub struct DataSource {
    name: String,
    bytes: u64,
}

fn source(path: &Path) -> Result<DataSource, String> {
    let metadata = path.symlink_metadata().map_err(|error| error.to_string())?;
    if !metadata.is_file() {
        return Err("Choose one regular file.".into());
    }
    Ok(DataSource {
        name: path
            .file_name()
            .ok_or("The file must have a name.")?
            .to_string_lossy()
            .into_owned(),
        bytes: metadata.len(),
    })
}

#[tauri::command]
pub async fn select_data_source(
    app: AppHandle,
    dropped: bool,
) -> Result<Option<DataSource>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let path = if dropped {
            let pending = workspace
                .dropped
                .lock()
                .map_err(lock_error)?
                .take()
                .transpose()?;
            let Some(mut paths) = pending else {
                return Ok(None);
            };
            if paths.len() != 1 {
                return Err("Choose one file at a time.".into());
            }
            paths.pop()
        } else {
            app.dialog()
                .file()
                .set_title("Choose a file for Data Studio")
                .blocking_pick_file()
                .map(|file| file.into_path().map_err(|error| error.to_string()))
                .transpose()?
        };
        let Some(path) = path else { return Ok(None) };
        let file = source(&path)?;
        *app.state::<DataJobs>().path.lock().map_err(lock_error)? = Some(path);
        Ok(Some(file))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn data_source(jobs: State<'_, DataJobs>) -> Result<Option<DataSource>, String> {
    jobs.path
        .lock()
        .map_err(lock_error)?
        .as_deref()
        .map(source)
        .transpose()
}

#[tauri::command]
pub fn clear_data_source(
    workspace: State<'_, PdfJobs>,
    jobs: State<'_, DataJobs>,
) -> Result<(), String> {
    let _interaction = Interaction::acquire(&workspace.interaction)?;
    *jobs.path.lock().map_err(lock_error)? = None;
    Ok(())
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChecksumAlgorithm {
    Sha256,
    Sha512,
    Blake3,
    Md5,
}

#[derive(Serialize)]
pub struct ChecksumResult {
    value: String,
    bytes: u64,
    matches: Option<bool>,
}

#[tauri::command]
pub async fn run_data_checksum(
    app: AppHandle,
    algorithm: ChecksumAlgorithm,
    expected: Option<String>,
) -> Result<ChecksumResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<DataJobs>();
        let path = jobs
            .path
            .lock()
            .map_err(lock_error)?
            .clone()
            .ok_or("Choose a file first.")?;
        let algorithm = match algorithm {
            ChecksumAlgorithm::Sha256 => Algorithm::Sha256,
            ChecksumAlgorithm::Sha512 => Algorithm::Sha512,
            ChecksumAlgorithm::Blake3 => Algorithm::Blake3,
            ChecksumAlgorithm::Md5 => Algorithm::Md5,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
        let result = checksum(&path, algorithm, expected.as_deref(), || {
            cancel.load(Ordering::Acquire)
        });
        *jobs.cancel.lock().map_err(lock_error)? = None;
        let result = result.map_err(|error| error.to_string())?;
        Ok(ChecksumResult {
            value: result.value,
            bytes: result.bytes,
            matches: result.matches,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn cancel_data_job(jobs: State<'_, DataJobs>) -> Result<bool, String> {
    let cancel = jobs.cancel.lock().map_err(lock_error)?;
    if let Some(cancel) = cancel.as_ref() {
        cancel.store(true, Ordering::Release);
    }
    Ok(cancel.is_some())
}
