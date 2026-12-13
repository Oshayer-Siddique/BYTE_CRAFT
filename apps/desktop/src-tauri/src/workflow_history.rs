use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager, State};

#[derive(Default)]
pub struct History(Mutex<()>);

#[derive(Serialize, Deserialize)]
pub struct Entry {
    id: String,
    input: String,
    operation: String,
    status: String,
    output: Option<PathBuf>,
    finished_at: u64,
}

fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("job-history"))
}

fn records(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_type().is_ok_and(|kind| kind.is_file())
                && entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name.strip_suffix(".json").is_some_and(valid_id))
        })
        .map(|entry| entry.path())
        .collect();
    paths.sort_unstable_by(|a, b| b.cmp(a));
    Ok(paths)
}

fn valid_id(id: &str) -> bool {
    id.len() == 24 && id.bytes().all(|byte| byte.is_ascii_digit())
}

fn read(path: &Path) -> Option<Entry> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(32_769)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 32_768 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

pub fn record(
    app: &AppHandle,
    input: &Path,
    operation: &str,
    status: &str,
    output: Option<PathBuf>,
) -> Result<(), String> {
    let state = app.state::<History>();
    let _guard = state.0.lock().map_err(|e| e.to_string())?;
    let folder = folder(app)?;
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?;
    let mut id = time.as_nanos();
    let (mut file, path) = loop {
        let path = folder.join(format!("{id:024}.json"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => break (file, path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => id += 1,
            Err(error) => return Err(error.to_string()),
        }
    };
    let entry = Entry {
        id: format!("{id:024}"),
        input: input
            .file_name()
            .unwrap_or(input.as_os_str())
            .to_string_lossy()
            .into_owned(),
        operation: operation.into(),
        status: status.into(),
        output,
        finished_at: time.as_secs(),
    };
    let bytes = serde_json::to_vec(&entry).map_err(|e| e.to_string())?;
    if let Err(error) = file.write_all(&bytes) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(error.to_string());
    }
    for old in records(&folder)?.into_iter().skip(50) {
        fs::remove_file(old).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn recent_workflow_jobs(
    app: AppHandle,
    state: State<'_, History>,
) -> Result<Vec<Entry>, String> {
    let _guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(records(&folder(&app)?)?
        .iter()
        .take(50)
        .filter_map(|path| read(path))
        .collect())
}

#[tauri::command]
pub fn clear_workflow_history(app: AppHandle, state: State<'_, History>) -> Result<(), String> {
    let _guard = state.0.lock().map_err(|e| e.to_string())?;
    for path in records(&folder(&app)?)? {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn open_workflow_output_folder(app: AppHandle, id: String) -> Result<(), String> {
    if !valid_id(&id) {
        return Err("Choose a recent job.".into());
    }
    let path = read(&folder(&app)?.join(format!("{id}.json")))
        .and_then(|entry| entry.output)
        .ok_or("The saved output is no longer in history.")?;
    let folder = if path.is_dir() {
        path.as_path()
    } else {
        path.parent().ok_or("The output folder is unavailable.")?
    };
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("The output folder is unavailable.".into());
    }
    crate::pdf_jobs::open_local_output(folder)
}
