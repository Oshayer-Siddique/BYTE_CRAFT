use super::{Interaction, PdfJobs, SavedOutput, lock_error};
use base64::{Engine, engine::general_purpose::STANDARD};
use bytecraft_core::video::{
    AudioExport, ClipRange, EncodeOptions, ExportResult, FrameOptions, GifOptions, LosslessResult,
    VideoFormat, VideoRate,
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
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
    clips: Mutex<Vec<PathBuf>>,
    playback: Mutex<Option<Arc<AtomicBool>>>,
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
    audio: Vec<String>,
    padding_supported: bool,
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
        let info = crate::engines::video_engine()?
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
            padding_supported: info.supports_padding_removal(&path),
            duration: info.format.duration,
            audio: info
                .streams
                .iter()
                .filter(|stream| stream.codec_type == "audio")
                .map(|stream| stream.codec_name.clone().unwrap_or_default())
                .collect(),
        };
        *app.state::<VideoJobs>().source.lock().map_err(lock_error)? = Some((path, source.clone()));
        Ok(Some(source))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case")]
pub enum VideoRequest {
    Lossless,
    Padding,
    Compress {
        options: EncodeOptions,
        rate: VideoRate,
    },
    Target {
        options: EncodeOptions,
        bytes: u64,
    },
    Convert {
        format: VideoFormat,
        copy: bool,
    },
    Trim {
        range: ClipRange,
        fast: bool,
    },
    Merge {
        order: Vec<usize>,
        copy: bool,
    },
    Audio {
        options: AudioExport,
    },
    Gif {
        options: GifOptions,
    },
    Frames {
        options: FrameOptions,
    },
}

impl VideoRequest {
    fn output(&self) -> (&'static str, &'static str) {
        match self {
            Self::Lossless => ("lossless", "mkv"),
            Self::Padding => ("optimized", "mp4"),
            Self::Compress { .. } => ("compressed", "mp4"),
            Self::Target { .. } => ("target-size", "mp4"),
            Self::Convert { format, .. } => ("converted", format.extension()),
            Self::Trim { .. } => ("trimmed", "mp4"),
            Self::Merge { .. } => ("merged", "mp4"),
            Self::Audio { options } => ("audio", options.format.extension()),
            Self::Gif { .. } => ("animation", "gif"),
            Self::Frames { .. } => ("frames", "png"),
        }
    }
}

#[tauri::command]
pub async fn select_video_clips(
    app: AppHandle,
    dropped: bool,
) -> Result<Option<Vec<String>>, String> {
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
            app.dialog()
                .file()
                .set_title("Choose videos to merge")
                .add_filter("Video", &["mp4", "mkv", "mov", "webm", "avi", "m4v", "ts"])
                .blocking_pick_files()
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
        if !(2..=8).contains(&paths.len()) {
            return Err("Choose two to eight videos.".into());
        }
        let engine = crate::engines::video_engine()?;
        for path in &paths {
            engine.inspect(path).map_err(|error| error.to_string())?;
        }
        let names = paths
            .iter()
            .map(|path| {
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        *app.state::<VideoJobs>().clips.lock().map_err(lock_error)? = paths;
        Ok(Some(names))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn as_export(result: LosslessResult) -> ExportResult {
    match result {
        LosslessResult::Saved {
            path,
            input_bytes,
            output_bytes,
            method,
        } => ExportResult::Saved {
            path,
            input_bytes,
            output_bytes,
            method,
            target_bytes: None,
        },
        LosslessResult::NoSavings { input_bytes } => ExportResult::NoSavings {
            input_bytes,
            target_bytes: None,
        },
    }
}

#[tauri::command]
pub async fn run_video_job(
    app: AppHandle,
    request: VideoRequest,
) -> Result<Option<ExportResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<VideoJobs>();
        let clips = if let VideoRequest::Merge { order, .. } = &request {
            let selected = jobs.clips.lock().map_err(lock_error)?;
            let mut sorted = order.clone();
            sorted.sort_unstable();
            if !(2..=8).contains(&order.len()) || !sorted.into_iter().eq(0..selected.len()) {
                return Err("Select and order the clips before merging.".into());
            }
            order
                .iter()
                .map(|&i| selected[i].clone())
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let input = if let Some(path) = clips.first() {
            path.clone()
        } else {
            jobs.source
                .lock()
                .map_err(lock_error)?
                .as_ref()
                .map(|(path, _)| path.clone())
                .ok_or("Choose a video first.")?
        };
        let engine = crate::engines::video_engine()?;
        let (suffix, extension) = request.output();
        let stem = input.file_stem().unwrap_or_default().to_string_lossy();
        let folder =
            matches!(&request, VideoRequest::Frames { options } if options.interval != 0.0);
        let destination = if folder {
            let Some(parent) = app
                .dialog()
                .file()
                .set_title("Choose a parent folder for the frame sequence")
                .blocking_pick_folder()
            else {
                return Ok(None);
            };
            parent
                .into_path()
                .map_err(|error| error.to_string())?
                .join(format!("{stem}-frames"))
        } else {
            let Some(destination) = app
                .dialog()
                .file()
                .set_title("Save video studio output")
                .add_filter(extension.to_uppercase(), &[extension])
                .set_file_name(format!("{stem}-{suffix}.{extension}"))
                .blocking_save_file()
            else {
                return Ok(None);
            };
            let mut destination = destination.into_path().map_err(|error| error.to_string())?;
            if destination.extension().is_none() {
                destination.set_extension(extension);
            }
            destination
        };
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
        let cancelled = || cancel.load(Ordering::Acquire);
        let progress = |stage| {
            let _ = app.emit("video-job-stage", stage);
        };
        let reporter = app.clone();
        let engine = engine.with_progress(move |update| {
            let _ = reporter.emit("video-job-progress", update);
        });
        let result = match request {
            VideoRequest::Lossless => engine
                .compress_lossless(&input, &destination, cancelled, progress)
                .map(as_export),
            VideoRequest::Padding => engine
                .remove_h264_padding(&input, &destination, cancelled, progress)
                .map(as_export),
            VideoRequest::Compress { options, rate } => {
                engine.compress_video(&input, &destination, options, rate, cancelled, progress)
            }
            VideoRequest::Target { options, bytes } => {
                engine.compress_to_size(&input, &destination, options, bytes, cancelled, progress)
            }
            VideoRequest::Convert { format, copy } => {
                engine.convert_video(&input, &destination, format, copy, cancelled, progress)
            }
            VideoRequest::Trim { range, fast } => {
                engine.trim_video(&input, &destination, range, fast, cancelled, progress)
            }
            VideoRequest::Merge { copy, .. } => {
                engine.merge_videos(&clips, &destination, copy, cancelled, progress)
            }
            VideoRequest::Audio { options } => {
                engine.extract_audio(&input, &destination, options, cancelled, progress)
            }
            VideoRequest::Gif { options } => {
                engine.create_gif(&input, &destination, options, cancelled, progress)
            }
            VideoRequest::Frames { options } => {
                engine.extract_frames(&input, &destination, options, cancelled, progress)
            }
        };
        *jobs.cancel.lock().map_err(lock_error)? = None;
        let result = result.map_err(|error| error.to_string())?;
        if let ExportResult::Saved { path, .. } = &result {
            *workspace.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
                path: path.clone(),
                extension: (!folder).then_some(extension),
            });
        }
        Ok(Some(result))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn video_compression_advice(
    app: AppHandle,
) -> Result<bytecraft_core::video::CompressionAdvice, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<VideoJobs>();
        let input = jobs
            .source
            .lock()
            .map_err(lock_error)?
            .as_ref()
            .map(|(path, _)| path.clone())
            .ok_or("Choose a video first.")?;
        crate::engines::video_engine()?
            .compression_advice(&input)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

fn pack_media(
    metadata: &impl Serialize,
    clips: impl IntoIterator<Item = Vec<u8>>,
) -> Result<tauri::ipc::Response, String> {
    let metadata = serde_json::to_vec(metadata).map_err(|error| error.to_string())?;
    let mut bytes = (metadata.len() as u32).to_le_bytes().to_vec();
    bytes.extend(metadata);
    for clip in clips {
        bytes.extend((clip.len() as u32).to_le_bytes());
        bytes.extend(clip);
    }
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn sample_video_compression(
    app: AppHandle,
    options: EncodeOptions,
    goal: bytecraft_core::video::SampleGoal,
    start: f64,
) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<VideoJobs>();
        let input = jobs
            .source
            .lock()
            .map_err(lock_error)?
            .as_ref()
            .map(|(path, _)| path.clone())
            .ok_or("Choose a video first.")?;
        let engine = crate::engines::video_engine()?;
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
        let sample = engine.compression_sample(
            &input,
            options,
            goal,
            start,
            || cancel.load(Ordering::Acquire),
            |stage| {
                let _ = app.emit("video-job-stage", stage);
            },
        );
        *jobs.cancel.lock().map_err(lock_error)? = None;
        let sample = sample.map_err(|error| error.to_string())?;
        pack_media(&sample.estimate, [sample.original, sample.compressed])
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn preview_video_segment(
    app: AppHandle,
    time: f64,
) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<VideoJobs>();
        let input = jobs
            .source
            .lock()
            .map_err(lock_error)?
            .as_ref()
            .map(|(path, _)| path.clone())
            .ok_or("Choose a video first.")?;
        let engine = crate::engines::video_engine()?;
        let token = Arc::new(AtomicBool::new(false));
        {
            let mut playback = jobs.playback.lock().map_err(lock_error)?;
            if let Some(older) = playback.replace(Arc::clone(&token)) {
                older.store(true, Ordering::Release);
            }
        }
        let result = engine.playback_segment(&input, time, || token.load(Ordering::Acquire));
        let mut playback = jobs.playback.lock().map_err(lock_error)?;
        if playback
            .as_ref()
            .is_some_and(|saved| Arc::ptr_eq(saved, &token))
        {
            *playback = None;
        }
        let (info, media) = result.map_err(|error| error.to_string())?;
        pack_media(&info, [media])
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn video_trim_keyframes(
    app: AppHandle,
    time: f64,
) -> Result<bytecraft_core::video::TrimKeyframes, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<VideoJobs>();
        let input = jobs
            .source
            .lock()
            .map_err(lock_error)?
            .as_ref()
            .map(|(path, _)| path.clone())
            .ok_or("Choose a video first.")?;
        crate::engines::video_engine()?
            .trim_keyframes(&input, time)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn preview_video_frame(app: AppHandle, time: f64) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let jobs = app.state::<VideoJobs>();
        let input = jobs
            .source
            .lock()
            .map_err(lock_error)?
            .as_ref()
            .map(|(path, _)| path.clone())
            .ok_or("Choose a video first.")?;
        crate::engines::video_engine()?
            .preview_frame(&input, time)
            .map(|bytes| format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn cancel_video_job(jobs: State<'_, VideoJobs>) -> Result<bool, String> {
    let cancel = jobs.cancel.lock().map_err(lock_error)?;
    if let Some(cancel) = cancel.as_ref() {
        cancel.store(true, Ordering::Release);
    }
    Ok(cancel.is_some())
}
