use super::{Interaction, PdfJobs, SavedOutput, lock_error};
use bytecraft_core::video::{
    AudioCompressionSettings, AudioJob, AudioSourceInfo, ExportResult, VideoEngine,
};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

const EXTENSIONS: &[&str] = &[
    "mp3", "wav", "flac", "aac", "m4a", "ogg", "oga", "opus", "aiff", "aif",
];

#[derive(Default)]
pub struct AudioJobs {
    selection: Mutex<Vec<PathBuf>>,
    cover: Mutex<Option<PathBuf>>,
    waveform: Mutex<Option<Arc<AtomicBool>>>,
    cancel: Mutex<Option<Arc<AtomicBool>>>,
}

#[derive(Serialize)]
pub struct AudioFile {
    name: String,
    bytes: u64,
    #[serde(flatten)]
    info: AudioSourceInfo,
}

fn inspect(path: &Path, engine: &VideoEngine) -> Result<AudioFile, String> {
    let name = path
        .file_name()
        .ok_or("Choose a named audio file.")?
        .to_string_lossy()
        .into_owned();
    let info = engine
        .inspect_audio(path)
        .map_err(|error| format!("{name}: {error}"))?;
    Ok(AudioFile {
        name,
        bytes: path.metadata().map_err(|error| error.to_string())?.len(),
        info,
    })
}

#[tauri::command]
pub async fn select_audio_files(
    app: AppHandle,
    dropped: bool,
    multiple: bool,
) -> Result<Option<Vec<AudioFile>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let paths = if dropped {
            workspace
                .dropped
                .lock()
                .map_err(lock_error)?
                .take()
                .transpose()?
        } else {
            let picker = app
                .dialog()
                .file()
                .set_title("Choose audio files")
                .add_filter("Audio", EXTENSIONS);
            let selected = if multiple {
                picker.blocking_pick_files()
            } else {
                picker.blocking_pick_file().map(|file| vec![file])
            };
            selected
                .map(|files| {
                    files
                        .into_iter()
                        .map(|file| file.into_path().map_err(|error| error.to_string()))
                        .collect::<Result<Vec<_>, _>>()
                })
                .transpose()?
        };
        let Some(paths) = paths else {
            return Ok(None);
        };
        if paths.is_empty() || paths.len() > 8 || (!multiple && paths.len() != 1) {
            return Err("Choose one audio file, or up to eight files in Merge.".into());
        }
        let engine = crate::engines::video_engine()?;
        let mut files = Vec::with_capacity(paths.len());
        for (index, path) in paths.iter().enumerate() {
            if paths[..index].contains(path) {
                return Err("Choose distinct audio files.".into());
            }
            files.push(inspect(path, &engine)?);
        }
        let jobs = app.state::<AudioJobs>();
        *jobs.selection.lock().map_err(lock_error)? = paths;
        *jobs.cover.lock().map_err(lock_error)? = None;
        Ok(Some(files))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn select_audio_cover(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let Some(file) = app
            .dialog()
            .file()
            .set_title("Choose cover art")
            .add_filter("Cover image", &["jpg", "jpeg", "png"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|error| error.to_string())?;
        let name = path
            .file_name()
            .ok_or("Choose a named image.")?
            .to_string_lossy()
            .into_owned();
        *app.state::<AudioJobs>().cover.lock().map_err(lock_error)? = Some(path);
        Ok(Some(name))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn preview_audio_clip(
    app: AppHandle,
    index: usize,
    start: f64,
) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let source = app
            .state::<AudioJobs>()
            .selection
            .lock()
            .map_err(lock_error)?
            .get(index)
            .cloned()
            .ok_or("Choose an audio file first.")?;
        let pcm = crate::engines::video_engine()?
            .preview_audio(&source, start, || false)
            .map_err(|error| error.to_string())?;
        Ok(tauri::ipc::Response::new(pcm))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn run_audio_job(
    app: AppHandle,
    action: AudioJob,
    use_cover: bool,
) -> Result<Option<ExportResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<AudioJobs>();
        let selection = jobs.selection.lock().map_err(lock_error)?.clone();
        let sources = if let AudioJob::Merge { order, .. } = &action {
            let mut indexes = order.clone();
            indexes.sort_unstable();
            if !(2..=8).contains(&order.len()) || !indexes.into_iter().eq(0..selection.len()) {
                return Err("Choose and order at least two audio files.".into());
            }
            order
                .iter()
                .map(|&index| selection[index].clone())
                .collect::<Vec<_>>()
        } else {
            vec![
                selection
                    .first()
                    .cloned()
                    .ok_or("Choose an audio file first.")?,
            ]
        };
        let input = &sources[0];
        let engine = crate::engines::video_engine()?;
        let info = engine
            .inspect_audio(input)
            .map_err(|error| error.to_string())?;
        let (suffix, format) = action.output(&info).map_err(|error| error.to_string())?;
        let extension = format.extension();
        let stem = input.file_stem().unwrap_or_default().to_string_lossy();
        let Some(destination) = app
            .dialog()
            .file()
            .set_title("Save audio output")
            .set_directory(input.parent().unwrap_or(input))
            .set_file_name(format!("{stem}-{suffix}.{extension}"))
            .add_filter(extension.to_uppercase(), &[extension])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let mut destination = destination.into_path().map_err(|error| error.to_string())?;
        if destination.extension().is_none() {
            destination.set_extension(extension);
        }
        let cover = if use_cover && matches!(&action, AudioJob::Metadata { .. }) {
            Some(
                jobs.cover
                    .lock()
                    .map_err(lock_error)?
                    .clone()
                    .ok_or("Choose cover art first.")?,
            )
        } else {
            None
        };
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.cancel.lock().map_err(lock_error)? = Some(cancel.clone());
        let progress_app = app.clone();
        let engine = engine.with_progress(move |update| {
            let _ = progress_app.emit("audio-job-progress", update);
        });
        let result = engine.export_audio_studio(
            &sources,
            &destination,
            action,
            cover.as_deref(),
            || cancel.load(Ordering::Relaxed),
            |stage| {
                let _ = app.emit("audio-job-stage", stage);
            },
        );
        *jobs.cancel.lock().map_err(lock_error)? = None;
        let result = result.map_err(|error| error.to_string())?;
        if let ExportResult::Saved { path, .. } = &result {
            *workspace.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
                path: path.clone(),
                extension: Some(extension),
            });
        }
        Ok(Some(result))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn cancel_audio_job(jobs: State<'_, AudioJobs>) -> Result<bool, String> {
    if let Some(token) = jobs.cancel.lock().map_err(lock_error)?.as_ref() {
        token.store(true, Ordering::Relaxed);
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
pub async fn compare_audio_clip(
    app: AppHandle,
    start: f64,
    settings: AudioCompressionSettings,
) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let source = app
            .state::<AudioJobs>()
            .selection
            .lock()
            .map_err(lock_error)?
            .first()
            .cloned()
            .ok_or("Choose an audio file first.")?;
        let sample = crate::engines::video_engine()?
            .compare_audio_sample(&source, start, settings, || false)
            .map_err(|error| error.to_string())?;
        let mut response = Vec::with_capacity(28 + sample.original.len() + sample.compressed.len());
        response.extend((sample.original.len() as u32).to_le_bytes());
        response.extend(sample.sample_bytes.to_le_bytes());
        response.extend(sample.estimated_bytes.to_le_bytes());
        response.extend(sample.seconds.to_le_bytes());
        response.extend(sample.original);
        response.extend(sample.compressed);
        Ok(tauri::ipc::Response::new(response))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn inspect_audio_waveform(app: AppHandle) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AudioJobs>();
        let source = state
            .selection
            .lock()
            .map_err(lock_error)?
            .first()
            .cloned()
            .ok_or("Choose an audio file first.")?;
        let engine = crate::engines::video_engine()?;
        let token = Arc::new(AtomicBool::new(false));
        if let Some(previous) = state
            .waveform
            .lock()
            .map_err(lock_error)?
            .replace(token.clone())
        {
            previous.store(true, Ordering::Relaxed);
        }
        let result = engine.audio_waveform(&source, || token.load(Ordering::Relaxed));
        let mut running = state.waveform.lock().map_err(lock_error)?;
        if running
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, &token))
        {
            *running = None;
        }
        let bytes = result.map_err(|error| error.to_string())?;
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn detect_audio_silence(app: AppHandle, threshold: i8) -> Result<[f64; 2], String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let source = app
            .state::<AudioJobs>()
            .selection
            .lock()
            .map_err(lock_error)?
            .first()
            .cloned()
            .ok_or("Choose an audio file first.")?;
        let range = crate::engines::video_engine()?
            .detect_audio_edges(&source, threshold, || false)
            .map_err(|error| error.to_string())?;
        Ok([range.start, range.end])
    })
    .await
    .map_err(|error| error.to_string())?
}
