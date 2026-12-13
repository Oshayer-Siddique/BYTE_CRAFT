use super::{Interaction, PdfJobs, SavedOutput, lock_error};
use bytecraft_core::video::{LosslessResult, VideoEngine};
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

#[derive(Default)]
pub struct VideoJobs {
    source: Mutex<Option<(PathBuf, VideoSource)>>,
    cancel: Mutex<Option<Arc<AtomicBool>>>,
}

#[derive(Clone, Serialize)]
pub struct VideoSource {
    name: String,
    bytes: u64,
    width: u32,
    height: u32,
    codec: String,
    duration: Option<String>,
}

#[tauri::command]
pub fn video_source(jobs: State<'_, VideoJobs>) -> Result<Option<VideoSource>, String> {
    Ok(jobs
        .source
        .lock()
        .map_err(lock_error)?
        .as_ref()
        .map(|(_, source)| source.clone()))
}

#[tauri::command]
pub async fn select_video_source(
    app: AppHandle,
    dropped: bool,
) -> Result<Option<VideoSource>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let path = if dropped {
            let selection = workspace
                .dropped
                .lock()
                .map_err(lock_error)?
                .take()
                .transpose()?;
            match selection {
                None => None,
                Some(mut paths) if paths.len() == 1 => paths.pop(),
                Some(_) => return Err("Choose one video at a time.".into()),
            }
        } else {
            app.dialog()
                .file()
                .set_title("Choose a video")
                .add_filter(
                    "Video",
                    &["mp4", "mkv", "mov", "webm", "avi", "m4v", "ts", "mts"],
                )
                .blocking_pick_file()
                .map(|file| file.into_path().map_err(|error| error.to_string()))
                .transpose()?
        };
        let Some(path) = path else {
            return Ok(None);
        };
        let info = VideoEngine::default()
            .inspect(&path)
            .map_err(|e| e.to_string())?;
        let video = info
            .streams
            .iter()
            .find(|s| s.codec_type == "video" && s.width.is_some() && s.height.is_some())
            .ok_or("Could not determine video dimensions.")?;
        let source = VideoSource {
            name: path
                .file_name()
                .ok_or("Choose a named file.")?
                .to_string_lossy()
                .into_owned(),
            bytes: path.metadata().map_err(|e| e.to_string())?.len(),
            width: video.width.unwrap_or_default(),
            height: video.height.unwrap_or_default(),
            codec: video.codec_name.clone().unwrap_or_default(),
            duration: info.format.duration,
        };
        *app.state::<VideoJobs>().source.lock().map_err(lock_error)? = Some((path, source.clone()));
        Ok(Some(source))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn suggested_name(path: &Path) -> String {
    format!(
        "{}-lossless.mkv",
        path.file_stem().unwrap_or_default().to_string_lossy()
    )
}

#[tauri::command]
pub async fn run_video_lossless(app: AppHandle) -> Result<Option<LosslessResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<VideoJobs>();
        let path = jobs
            .source
            .lock()
            .map_err(lock_error)?
            .as_ref()
            .map(|(path, _)| path.clone())
            .ok_or("Choose a video first.")?;
        let Some(destination) = app
            .dialog()
            .file()
            .set_title("Save a lossless copy")
            .add_filter("Matroska video", &["mkv"])
            .set_file_name(suggested_name(&path))
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let mut destination = destination.into_path().map_err(|e| e.to_string())?;
        if destination.extension().is_none() {
            destination.set_extension("mkv");
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
        let result = VideoEngine::default().compress_lossless(
            &path,
            &destination,
            || cancel.load(Ordering::Acquire),
            |stage| {
                let _ = app.emit("video-job-stage", stage);
            },
        );
        *jobs.cancel.lock().map_err(lock_error)? = None;
        let result = result.map_err(|e| e.to_string())?;
        if let LosslessResult::Saved { path, .. } = &result {
            *workspace.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
                path: path.clone(),
                extension: Some("mkv"),
            });
        }
        Ok(Some(result))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn cancel_video_job(jobs: State<'_, VideoJobs>) -> Result<bool, String> {
    let cancel = jobs.cancel.lock().map_err(lock_error)?;
    if let Some(cancel) = cancel.as_ref() {
        cancel.store(true, Ordering::Release);
    }
    Ok(cancel.is_some())
}
