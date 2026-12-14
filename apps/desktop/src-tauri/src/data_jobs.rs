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

use super::SavedOutput;
use bytecraft_core::data::{Conversion, TableFormat, TableOptions, convert_table};

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum DataTableFormat {
    Csv,
    Tsv,
    Json,
}

impl From<DataTableFormat> for TableFormat {
    fn from(format: DataTableFormat) -> Self {
        match format {
            DataTableFormat::Csv => Self::Csv,
            DataTableFormat::Tsv => Self::Tsv,
            DataTableFormat::Json => Self::Json,
        }
    }
}

#[derive(Deserialize)]
pub struct TableRequest {
    from: DataTableFormat,
    to: DataTableFormat,
    header: bool,
    input_delimiter: Option<char>,
    output_delimiter: Option<char>,
    quote: char,
}

#[derive(Serialize)]
pub struct DataConversion {
    path: String,
    bytes: u64,
    note: Option<&'static str>,
}

async fn run_conversion(
    app: AppHandle,
    extension: &'static str,
    convert: impl FnOnce(&Path, &Path, &AtomicBool) -> std::io::Result<Conversion> + Send + 'static,
) -> Result<Option<DataConversion>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<DataJobs>();
        let input = jobs
            .path
            .lock()
            .map_err(lock_error)?
            .clone()
            .ok_or("Choose a source file first.")?;
        let name = input.file_stem().unwrap_or_default().to_string_lossy();
        let Some(destination) = app
            .dialog()
            .file()
            .set_title("Save converted file")
            .add_filter(extension.to_ascii_uppercase(), &[extension])
            .set_file_name(format!("{name}-converted.{extension}"))
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let mut destination = destination.into_path().map_err(|error| error.to_string())?;
        if destination.extension().is_none() {
            destination.set_extension(extension);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
        let converted = convert(&input, &destination, &cancel);
        *jobs.cancel.lock().map_err(lock_error)? = None;
        let converted = converted.map_err(|error| error.to_string())?;
        *workspace.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
            path: converted.path.clone(),
            extension: Some(extension),
        });
        Ok(Some(DataConversion {
            path: converted.path.to_string_lossy().into_owned(),
            bytes: converted.bytes,
            note: converted.note,
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn run_data_table(
    app: AppHandle,
    request: TableRequest,
) -> Result<Option<DataConversion>, String> {
    let to = TableFormat::from(request.to);
    run_conversion(app, to.extension(), move |input, output, cancel| {
        convert_table(
            input,
            output,
            request.from.into(),
            to,
            TableOptions {
                header: request.header,
                input_delimiter: request.input_delimiter,
                output_delimiter: request.output_delimiter,
                quote: request.quote,
            },
            || cancel.load(Ordering::Acquire),
        )
    })
    .await
}

use bytecraft_core::data::{StructuredFormat, convert_structured};

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum DataStructuredFormat {
    Json,
    Yaml,
    Toml,
    Xml,
}

impl From<DataStructuredFormat> for StructuredFormat {
    fn from(format: DataStructuredFormat) -> Self {
        match format {
            DataStructuredFormat::Json => Self::Json,
            DataStructuredFormat::Yaml => Self::Yaml,
            DataStructuredFormat::Toml => Self::Toml,
            DataStructuredFormat::Xml => Self::Xml,
        }
    }
}

#[tauri::command]
pub async fn run_data_structured(
    app: AppHandle,
    from: DataStructuredFormat,
    to: DataStructuredFormat,
) -> Result<Option<DataConversion>, String> {
    let to = StructuredFormat::from(to);
    run_conversion(app, to.extension(), move |input, output, cancel| {
        convert_structured(input, output, from.into(), to, || {
            cancel.load(Ordering::Acquire)
        })
    })
    .await
}
