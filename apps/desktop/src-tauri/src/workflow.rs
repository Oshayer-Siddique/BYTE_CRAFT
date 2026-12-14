use bytecraft_core::{
    archive, data,
    pdf::{CompressionMode, CompressionResult},
    raster_image,
    video::{AudioJob, AudioStudioFormat, ExportResult, LosslessResult},
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

const MAX_INPUTS: usize = 32;

#[derive(Default)]
pub struct Workflow {
    files: Mutex<Vec<PathBuf>>,
    destination: Mutex<Option<PathBuf>>,
    active: Mutex<Option<Arc<AtomicBool>>>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    PdfLossless,
    PdfBalanced,
    ImagePng,
    ImageJpeg,
    VideoLossless,
    ArchiveExtract,
    CsvJson,
    AudioLossless,
    AudioWav,
    AudioMp3,
    AudioOpus,
}

impl Operation {
    fn label(self) -> &'static str {
        match self {
            Self::PdfLossless => "PDF lossless compression",
            Self::PdfBalanced => "PDF balanced compression",
            Self::ImagePng => "Convert image to PNG",
            Self::ImageJpeg => "Convert image to JPEG",
            Self::VideoLossless => "Video lossless compression",
            Self::ArchiveExtract => "Extract archive",
            Self::CsvJson => "Convert CSV to JSON",
            Self::AudioLossless => "Audio Maximum Lossless",
            Self::AudioWav => "Convert audio to WAV",
            Self::AudioMp3 => "Compress audio to MP3",
            Self::AudioOpus => "Compress audio to Opus",
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Self::PdfLossless | Self::PdfBalanced => "-compressed.pdf",
            Self::ImagePng => "-converted.png",
            Self::ImageJpeg => "-converted.jpg",
            Self::VideoLossless => "-lossless.mkv",
            Self::ArchiveExtract => "-extracted",
            Self::CsvJson => "-converted.json",
            Self::AudioLossless => "-lossless.flac",
            Self::AudioWav => "-converted.wav",
            Self::AudioMp3 => "-compressed.mp3",
            Self::AudioOpus => "-compressed.opus",
        }
    }
}

#[derive(Serialize)]
pub struct Input {
    name: String,
    bytes: u64,
}

#[derive(Serialize)]
pub struct Outcome {
    status: &'static str,
    output: Option<PathBuf>,
    detail: Option<String>,
}

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[tauri::command]
pub async fn pick_workflow_inputs(app: AppHandle) -> Result<Option<Vec<Input>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(files) = app.dialog().file().blocking_pick_files() else {
            return Ok(None);
        };
        if files.is_empty() || files.len() > MAX_INPUTS {
            return Err(format!("Choose 1 to {MAX_INPUTS} files."));
        }
        let mut paths = Vec::with_capacity(files.len());
        let mut inputs = Vec::with_capacity(files.len());
        for file in files {
            let path = file.into_path().map_err(err)?.canonicalize().map_err(err)?;
            let metadata = path.metadata().map_err(err)?;
            if !metadata.is_file() || paths.contains(&path) {
                return Err("Choose distinct regular files.".into());
            }
            inputs.push(Input {
                name: path
                    .file_name()
                    .ok_or("Missing file name.")?
                    .to_string_lossy()
                    .into_owned(),
                bytes: metadata.len(),
            });
            paths.push(path);
        }
        *app.state::<Workflow>().files.lock().map_err(err)? = paths;
        Ok(Some(inputs))
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub async fn pick_workflow_destination(app: AppHandle) -> Result<Option<PathBuf>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Workflow>();
        let previous = state.destination.lock().map_err(err)?.clone();
        let source_folder = state
            .files
            .lock()
            .map_err(err)?
            .first()
            .and_then(|path| path.parent())
            .map(Path::to_path_buf);
        let mut picker = app.dialog().file().set_title("Choose batch output folder");
        if let Some(folder) = previous.or(source_folder).filter(|path| path.is_dir()) {
            picker = picker.set_directory(folder);
        }
        let Some(folder) = picker.blocking_pick_folder() else {
            return Ok(None);
        };
        let folder = folder
            .into_path()
            .map_err(err)?
            .canonicalize()
            .map_err(err)?;
        if !folder.is_dir() {
            return Err("Choose a folder.".into());
        }
        *app.state::<Workflow>().destination.lock().map_err(err)? = Some(folder.clone());
        Ok(Some(folder))
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub fn use_workflow_source_folder(
    state: State<'_, Workflow>,
    index: usize,
) -> Result<PathBuf, String> {
    let folder = state
        .files
        .lock()
        .map_err(err)?
        .get(index)
        .and_then(|path| path.parent())
        .ok_or("Choose an input file first.")?
        .to_path_buf();
    *state.destination.lock().map_err(err)? = Some(folder.clone());
    Ok(folder)
}

fn process(
    operation: Operation,
    input: &Path,
    output: &Path,
    quality: u8,
    audio_kbps: u16,
    cancelled: impl Fn() -> bool,
) -> Result<bool, String> {
    match operation {
        Operation::PdfLossless | Operation::PdfBalanced => {
            let mode = if matches!(operation, Operation::PdfBalanced) {
                CompressionMode::Balanced
            } else {
                CompressionMode::Lossless
            };
            crate::pdf_jobs::configured_qpdf()?
                .compress(input, mode, output, cancelled)
                .map(|result| matches!(result, CompressionResult::Compressed { .. }))
                .map_err(err)
        }
        Operation::ImagePng | Operation::ImageJpeg => {
            let format = if matches!(operation, Operation::ImagePng) {
                raster_image::RasterImageFormat::Png
            } else {
                raster_image::RasterImageFormat::Jpeg
            };
            raster_image::convert(input, output, format, quality, cancelled)
                .map(|_| true)
                .map_err(err)
        }
        Operation::AudioLossless
        | Operation::AudioWav
        | Operation::AudioMp3
        | Operation::AudioOpus => {
            let action = match operation {
                Operation::AudioLossless => AudioJob::Lossless {
                    effort: Default::default(),
                },
                Operation::AudioWav => AudioJob::Convert {
                    format: AudioStudioFormat::Wav,
                },
                Operation::AudioMp3 | Operation::AudioOpus => AudioJob::Compress {
                    format: if matches!(operation, Operation::AudioMp3) {
                        AudioStudioFormat::Mp3
                    } else {
                        AudioStudioFormat::Opus
                    },
                    kbps: audio_kbps,
                    rate: None,
                    channels: None,
                },
                _ => unreachable!("only audio batch operations"),
            };
            crate::engines::video_engine()?
                .export_audio_studio(
                    &[input.to_path_buf()],
                    output,
                    action,
                    None,
                    cancelled,
                    |_| {},
                )
                .map(|result| matches!(result, ExportResult::Saved { .. }))
                .map_err(err)
        }
        Operation::VideoLossless => crate::engines::video_engine()?
            .compress_lossless(input, output, cancelled, |_| {})
            .map(|result| matches!(result, LosslessResult::Saved { .. }))
            .map_err(err),
        Operation::CsvJson => data::convert_table(
            input,
            output,
            data::TableFormat::Csv,
            data::TableFormat::Json,
            data::TableOptions {
                header: true,
                input_delimiter: None,
                output_delimiter: None,
                quote: '"',
            },
            cancelled,
        )
        .map(|_| true)
        .map_err(err),
        Operation::ArchiveExtract => archive::extract_archive(input, output, None, cancelled)
            .map(|_| true)
            .map_err(err),
    }
}

#[tauri::command]
pub async fn run_workflow_file(
    app: AppHandle,
    operation: Operation,
    index: usize,
    quality: u8,
    remember: bool,
    audio_kbps: Option<u16>,
) -> Result<Outcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !(1..=100).contains(&quality) {
            return Err("Choose JPEG quality between 1 and 100.".into());
        }
        let state = app.state::<Workflow>();
        let input = state
            .files
            .lock()
            .map_err(err)?
            .get(index)
            .cloned()
            .ok_or("Choose an input file first.")?;
        let folder = state
            .destination
            .lock()
            .map_err(err)?
            .clone()
            .ok_or("Choose an output folder first.")?;
        let stem = input
            .file_stem()
            .ok_or("Missing file name.")?
            .to_string_lossy();
        let output = folder.join(format!("{stem}{}", operation.suffix()));
        let token = Arc::new(AtomicBool::new(false));
        {
            let mut active = state.active.lock().map_err(err)?;
            if active.is_some() {
                return Err("A batch file is already running.".into());
            }
            *active = Some(token.clone());
        }
        let result = process(
            operation,
            &input,
            &output,
            quality,
            audio_kbps.unwrap_or(128),
            || token.load(Ordering::Relaxed),
        );
        *state.active.lock().map_err(err)? = None;
        let outcome = match result {
            Ok(true) => Outcome {
                status: "Saved",
                output: Some(output),
                detail: None,
            },
            Ok(false) => Outcome {
                status: "Original retained",
                output: None,
                detail: None,
            },
            Err(detail) => Outcome {
                status: if token.load(Ordering::Relaxed) {
                    "Cancelled"
                } else {
                    "Failed"
                },
                output: None,
                detail: Some(detail),
            },
        };
        if remember
            && let Err(error) = crate::workflow_history::record(
                &app,
                &input,
                operation.label(),
                outcome.status,
                outcome.output.clone(),
            )
        {
            let mut outcome = outcome;
            let note = format!("Could not write recent jobs: {error}");
            outcome.detail = Some(match outcome.detail {
                Some(detail) => format!("{detail} {note}"),
                None => note,
            });
            return Ok(outcome);
        }
        Ok(outcome)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub fn cancel_workflow_file(state: State<'_, Workflow>) -> Result<(), String> {
    if let Some(token) = state.active.lock().map_err(err)?.as_ref() {
        token.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[derive(Serialize)]
pub struct FileDetails {
    format: String,
    properties: Vec<String>,
    warning: Option<String>,
}

#[tauri::command]
pub async fn inspect_workflow_file(
    app: AppHandle,
    operation: Operation,
    index: usize,
) -> Result<FileDetails, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use bytecraft_core::format::{FileFormat, detect};
        use std::{
            fs::File,
            time::{Duration, Instant},
        };
        let path = app
            .state::<Workflow>()
            .files
            .lock()
            .map_err(err)?
            .get(index)
            .cloned()
            .ok_or("Choose an input file first.")?;
        let detection = detect(File::open(&path).map_err(err)?, Some(&path)).map_err(err)?;
        let mut format = detection
            .format
            .map(|kind| format!("{kind:?}"))
            .unwrap_or_else(|| "Unconfirmed format".into());
        let mut properties = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(15);
        let timed_out = || Instant::now() >= deadline;
        let probe: Result<(), String> = (|| {
            match operation {
                Operation::PdfLossless | Operation::PdfBalanced => {
                    if detection.format != Some(FileFormat::Pdf) {
                        return Err("The file does not have a PDF signature.".into());
                    }
                    let pages = crate::pdf_jobs::configured_qpdf()?
                        .inspect_page_count(&path, timed_out)
                        .map_err(err)?;
                    properties.push(format!("{pages} pages"));
                }
                Operation::ImagePng | Operation::ImageJpeg => {
                    let preview = raster_image::preview(&path, timed_out).map_err(err)?;
                    format = preview.format.extension().to_uppercase();
                    properties.push(format!("{} × {} pixels", preview.width, preview.height));
                }
                Operation::AudioLossless
                | Operation::AudioWav
                | Operation::AudioMp3
                | Operation::AudioOpus => {
                    let info = crate::engines::video_engine()?
                        .inspect_audio(&path)
                        .map_err(err)?;
                    format = info.codec.to_uppercase();
                    properties.push(format!(
                        "{:.2} seconds · {} Hz · {} channels",
                        info.seconds, info.sample_rate, info.channels
                    ));
                    if matches!(operation, Operation::AudioLossless) && !info.lossless_eligible {
                        return Err(
                            "This codec is unsupported for sample-verified lossless compression."
                                .into(),
                        );
                    }
                }
                Operation::VideoLossless => {
                    let info = crate::engines::video_engine()?
                        .inspect(&path)
                        .map_err(err)?;
                    format = "Video".into();
                    if let Some(seconds) = info.format.duration {
                        properties.push(format!("{seconds} seconds"));
                    }
                    for stream in info.streams.iter().take(16) {
                        let mut label = format!(
                            "{} · {}",
                            stream.codec_type,
                            stream.codec_name.as_deref().unwrap_or("unknown codec")
                        );
                        if let (Some(width), Some(height)) = (stream.width, stream.height) {
                            label.push_str(&format!(" · {width} × {height} pixels"));
                        }
                        properties.push(label);
                    }
                    if info.streams.len() > 16 {
                        properties.push(format!("{} additional tracks", info.streams.len() - 16));
                    }
                }
                Operation::ArchiveExtract => {
                    let report =
                        archive::inspect_archive(&path, None, false, timed_out).map_err(err)?;
                    format = report.format.into();
                    properties.push(format!("{} entries", report.entries.len()));
                    properties.extend(report.entries.into_iter().take(8).map(|entry| entry.path));
                }
                Operation::CsvJson => {
                    if detection.format.is_some() {
                        return Err("Choose a UTF-8 CSV file with a header row.".into());
                    }
                    properties.push("This operation expects UTF-8 CSV with a header row.".into());
                }
            }
            Ok(())
        })();
        let warning = if detection.extension_conflict {
            Some(match probe {
                Ok(()) => "The file extension differs from the detected signature.".into(),
                Err(error) => {
                    format!("The file extension differs from the detected signature. {error}")
                }
            })
        } else {
            probe.err()
        };
        Ok(FileDetails {
            format,
            properties,
            warning,
        })
    })
    .await
    .map_err(err)?
}
