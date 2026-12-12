use super::{
    Interaction, PdfJobs, SavedOutput, SourceFile, SourceKind, find_document_browser, lock_error,
    ordered_selection, replace_selection, webp_program,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use bytecraft_core::raster_image::{
    self, IMAGE_EXTENSIONS, ImageCompression, ImageCompressionResult, ImageSize, ImageTarget,
    RasterImageFormat, ResizeMode, TargetEncoding, TargetResult,
};
use serde::{Deserialize, Serialize};
use std::{
    num::NonZeroU64,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Gif,
    Jpeg,
    Png,
    Webp,
    Bmp,
    Tiff,
}

impl From<Format> for RasterImageFormat {
    fn from(value: Format) -> Self {
        match value {
            Format::Jpeg => Self::Jpeg,
            Format::Png => Self::Png,
            Format::Webp => Self::WebP,
            Format::Bmp => Self::Bmp,
            Format::Tiff => Self::Tiff,
            Format::Gif => Self::Gif,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompressionFormat {
    Jpeg,
    Png,
    WebpLossless,
    WebpLossy,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResizeFit {
    Exact,
    Fit,
    Fill,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResizeRequest {
    Pixels {
        width: u32,
        height: u32,
        mode: ResizeFit,
    },
    Percent {
        percent: u16,
    },
}

impl From<ResizeRequest> for ImageSize {
    fn from(request: ResizeRequest) -> Self {
        match request {
            ResizeRequest::Pixels {
                width,
                height,
                mode,
            } => Self::Pixels {
                width,
                height,
                mode: match mode {
                    ResizeFit::Exact => ResizeMode::Exact,
                    ResizeFit::Fit => ResizeMode::Fit,
                    ResizeFit::Fill => ResizeMode::Fill,
                },
            },
            ResizeRequest::Percent { percent } => Self::Percent(percent),
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetFormat {
    Jpeg,
    Webp,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WatermarkRequest {
    Text { text: String, color: [u8; 3] },
    Logo { base64: String },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImageRequest {
    GifCreate {
        order: Vec<usize>,
        delay_ms: u16,
        plays: u16,
    },
    GifExtract,
    Svg {
        format: Format,
        quality: u8,
        size: Option<(u32, u32)>,
    },
    CleanMetadata,
    Watermark {
        format: Format,
        content: WatermarkRequest,
        x_percent: f64,
        y_percent: f64,
        width_percent: f64,
        opacity: u8,
    },
    Rotate {
        format: Format,
        degrees: u16,
        horizontal: bool,
        vertical: bool,
    },
    Crop {
        format: Format,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
    Target {
        format: TargetFormat,
        bytes: NonZeroU64,
        minimum_quality: u8,
        allow_resize: bool,
    },
    Resize {
        format: Format,
        quality: u8,
        size: ResizeRequest,
    },
    Convert {
        format: Format,
        quality: u8,
    },
    Compress {
        format: CompressionFormat,
        quality: u8,
    },
}

#[derive(Serialize)]
pub struct PreviewResult {
    format: &'static str,
    width: u32,
    height: u32,
    png: String,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImageSummary {
    Frames {
        path: String,
        frames: usize,
        output_bytes: u64,
    },
    Saved {
        path: String,
        format: &'static str,
        width: u32,
        height: u32,
        input_bytes: u64,
        output_bytes: u64,
        target_bytes: Option<u64>,
        quality: Option<u8>,
    },
    TargetOriginal {
        input_bytes: u64,
        target_bytes: u64,
        smallest_candidate: Option<u64>,
    },
    NoSavings {
        input_bytes: u64,
        candidate_bytes: u64,
    },
}

fn selected_image(jobs: &PdfJobs) -> Result<PathBuf, String> {
    let selection = jobs.selection.lock().map_err(lock_error)?;
    match selection.paths.as_slice() {
        [source] if matches!(selection.kind, Some(SourceKind::Image | SourceKind::Gif)) => {
            Ok(source.clone())
        }
        _ => Err("Choose one image to open in Image Studio.".into()),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImagePickerMode {
    Still,
    Svg,
    Gif,
}

#[tauri::command]
pub async fn pick_studio_image(
    app: AppHandle,
    mode: Option<ImagePickerMode>,
) -> Result<Option<Vec<SourceFile>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&jobs.interaction)?;
        let dialog = app.dialog().file();
        let files = match mode {
            Some(ImagePickerMode::Svg) => dialog
                .add_filter("SVG artwork", &["svg"])
                .blocking_pick_file()
                .map(|file| vec![file]),
            Some(ImagePickerMode::Still) => dialog
                .add_filter("Images", IMAGE_EXTENSIONS)
                .blocking_pick_file()
                .map(|file| vec![file]),
            Some(ImagePickerMode::Gif) => dialog
                .set_title("Choose a GIF or select animation frames")
                .add_filter("Images", IMAGE_EXTENSIONS)
                .blocking_pick_files(),
            None => {
                let mut extensions = IMAGE_EXTENSIONS.to_vec();
                extensions.push("svg");
                dialog
                    .add_filter("Images", &extensions)
                    .blocking_pick_files()
            }
        };
        let Some(files) = files else {
            return Ok(None);
        };
        let paths = files
            .into_iter()
            .map(|file| file.into_path().map_err(|error| error.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        replace_selection(&jobs, paths, None).map(Some)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn selected_art(jobs: &PdfJobs) -> Result<(PathBuf, SourceKind), String> {
    let selection = jobs.selection.lock().map_err(lock_error)?;
    match (selection.paths.as_slice(), selection.kind) {
        ([path], Some(kind @ (SourceKind::Svg | SourceKind::Image | SourceKind::Gif))) => {
            Ok((path.clone(), kind))
        }
        _ => Err("Choose one image.".into()),
    }
}

#[tauri::command]
pub async fn preview_studio_image(app: AppHandle) -> Result<PreviewResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let _preview = Interaction::acquire(&jobs.image_preview)?;
        let (source, kind) = selected_art(&jobs)?;
        if kind == SourceKind::Svg {
            let result = raster_image::preview_svg(&source, &find_document_browser()?, || false)
                .map_err(|error| error.to_string())?;
            return Ok(PreviewResult {
                format: "svg",
                width: result.width,
                height: result.height,
                png: STANDARD.encode(result.png),
            });
        }
        let image = raster_image::preview(&source, || false).map_err(|error| error.to_string())?;
        Ok(PreviewResult {
            format: image.format.extension(),
            width: image.width,
            height: image.height,
            png: STANDARD.encode(image.png),
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Serialize)]
pub struct MetadataSummary {
    orientation: u8,
    exif: bool,
    gps: bool,
    xmp: bool,
    iptc: bool,
    color_profile: bool,
    camera: Option<String>,
    captured: Option<String>,
}

#[tauri::command]
pub async fn read_image_metadata(app: AppHandle) -> Result<MetadataSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let _preview = Interaction::acquire(&jobs.image_preview)?;
        let data = raster_image::inspect_metadata(&selected_image(&jobs)?, || false)
            .map_err(|error| error.to_string())?;
        Ok(MetadataSummary {
            orientation: data.orientation,
            exif: data.exif,
            gps: data.gps,
            xmp: data.xmp,
            iptc: data.iptc,
            color_profile: data.color_profile,
            camera: data.camera,
            captured: data.captured,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn run_studio_image(
    app: AppHandle,
    request: ImageRequest,
) -> Result<Option<ImageSummary>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&jobs.interaction)?;
        if matches!(
            request,
            ImageRequest::GifCreate { .. } | ImageRequest::GifExtract
        ) {
            return run_gif_job(&app, &jobs, request);
        }
        let (source, source_kind) = selected_art(&jobs)?;
        if matches!(request, ImageRequest::Svg { .. }) != (source_kind == SourceKind::Svg) {
            return Err("Select the converter that matches the selected image.".into());
        }
        *jobs.last_output.lock().map_err(lock_error)? = None;
        *jobs.last_saved_pdf.lock().map_err(lock_error)? = None;
        let encoder = if matches!(
            request,
            ImageRequest::Compress {
                format: CompressionFormat::WebpLossy,
                ..
            } | ImageRequest::Target {
                format: TargetFormat::Webp,
                ..
            }
        ) {
            Some(webp_program()?)
        } else {
            None
        };
        let (format, suffix) = match &request {
            ImageRequest::GifCreate { .. } | ImageRequest::GifExtract => {
                unreachable!("GIF jobs are handled before still images")
            }

            ImageRequest::Svg { format, .. } => ((*format).into(), "exported"),
            ImageRequest::CleanMetadata => (RasterImageFormat::Png, "cleaned"),
            ImageRequest::Watermark { format, .. } => ((*format).into(), "watermarked"),
            ImageRequest::Rotate { format, .. } => ((*format).into(), "transformed"),
            ImageRequest::Crop { format, .. } => ((*format).into(), "cropped"),
            ImageRequest::Convert { format, .. } => ((*format).into(), "converted"),
            ImageRequest::Resize { format, .. } => ((*format).into(), "resized"),
            ImageRequest::Compress { format, .. } => (
                match format {
                    CompressionFormat::Png => RasterImageFormat::Png,
                    CompressionFormat::Jpeg => RasterImageFormat::Jpeg,
                    _ => RasterImageFormat::WebP,
                },
                "compressed",
            ),
            ImageRequest::Target { format, .. } => (
                match format {
                    TargetFormat::Jpeg => RasterImageFormat::Jpeg,
                    TargetFormat::Webp => RasterImageFormat::WebP,
                },
                "target",
            ),
        };
        let extension = format.extension();
        let stem = source
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("image");
        let Some(target) = app
            .dialog()
            .file()
            .set_title("Save image copy")
            .set_file_name(format!("{stem}-{suffix}.{extension}"))
            .add_filter("Image", format.file_extensions())
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let target = target.into_path().map_err(|error| error.to_string())?;
        let cancel = Arc::new(AtomicBool::new(false));
        *jobs.image_cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
        let cancelled = || cancel.load(Ordering::Acquire);
        let browser = if source_kind == SourceKind::Svg
            || matches!(
                &request,
                ImageRequest::Watermark {
                    content: WatermarkRequest::Text { .. },
                    ..
                }
            ) {
            find_document_browser().map(Some)
        } else {
            Ok(None)
        };
        let result = (|| {
            let image = match request {
                ImageRequest::GifCreate { .. } | ImageRequest::GifExtract => {
                    unreachable!("GIF jobs are handled before still images")
                }

                ImageRequest::Svg { quality, size, .. } => {
                    let browser = browser
                        .as_ref()
                        .map_err(|error| raster_image::ImageJobError::Browser(error.clone()))?
                        .as_deref()
                        .ok_or(raster_image::ImageJobError::Invalid(
                            "Chromium is unavailable.",
                        ))?;
                    raster_image::convert_svg(
                        &source,
                        &target,
                        raster_image::SvgConversion {
                            browser,
                            format,
                            size,
                            quality,
                        },
                        cancelled,
                    )?
                }
                ImageRequest::CleanMetadata => {
                    raster_image::clean_metadata(&source, &target, cancelled)?
                }
                ImageRequest::Watermark {
                    content,
                    x_percent,
                    y_percent,
                    width_percent,
                    opacity,
                    ..
                } => {
                    use raster_image::{ImageJobError, ImageWatermark, WatermarkContent};
                    let logo;
                    let content = match &content {
                        WatermarkRequest::Text { text, color } => WatermarkContent::Text {
                            text,
                            color: *color,
                            browser: browser
                                .as_ref()
                                .map_err(|error| ImageJobError::Browser(error.clone()))?
                                .as_deref()
                                .ok_or(ImageJobError::Invalid("Chromium is unavailable."))?,
                        },
                        WatermarkRequest::Logo { base64 } => {
                            if base64.len() > 11_184_812 {
                                return Err(ImageJobError::Invalid("Choose a logo up to 8 MiB."));
                            }
                            logo = STANDARD.decode(base64).map_err(|_| {
                                ImageJobError::Invalid("Could not decode the logo.")
                            })?;
                            WatermarkContent::Logo(&logo)
                        }
                    };
                    raster_image::watermark(
                        &source,
                        &target,
                        format,
                        ImageWatermark {
                            content,
                            x_percent,
                            y_percent,
                            width_percent,
                            opacity,
                        },
                        cancelled,
                    )?
                }
                ImageRequest::Rotate {
                    degrees,
                    horizontal,
                    vertical,
                    ..
                } => {
                    use raster_image::{OrientationEdit, Rotation};
                    let rotation = match degrees {
                        0 => Rotation::None,
                        90 => Rotation::Quarter,
                        180 => Rotation::Half,
                        270 => Rotation::ThreeQuarters,
                        _ => {
                            return Err(raster_image::ImageJobError::Invalid(
                                "Choose a quarter-turn rotation.",
                            ));
                        }
                    };
                    raster_image::rotate_flip(
                        &source,
                        &target,
                        format,
                        OrientationEdit {
                            rotation,
                            horizontal,
                            vertical,
                        },
                        cancelled,
                    )?
                }
                ImageRequest::Crop {
                    x,
                    y,
                    width,
                    height,
                    ..
                } => raster_image::crop(
                    &source,
                    &target,
                    format,
                    raster_image::CropRect {
                        x,
                        y,
                        width,
                        height,
                    },
                    cancelled,
                )?,
                ImageRequest::Convert { quality, .. } => {
                    raster_image::convert(&source, &target, format, quality, cancelled)?
                }
                ImageRequest::Resize { quality, size, .. } => {
                    raster_image::resize(&source, &target, format, quality, size.into(), cancelled)?
                }
                ImageRequest::Compress { format, quality } => {
                    let settings = match format {
                        CompressionFormat::Png => ImageCompression::Png,
                        CompressionFormat::Jpeg => ImageCompression::Jpeg { quality },
                        CompressionFormat::WebpLossless => ImageCompression::LosslessWebP,
                        CompressionFormat::WebpLossy => ImageCompression::LossyWebP {
                            quality,
                            executable: encoder.as_deref().ok_or(
                                raster_image::ImageJobError::Invalid("cwebp is unavailable."),
                            )?,
                        },
                    };
                    match raster_image::compress(&source, &target, settings, cancelled)? {
                        ImageCompressionResult::Saved(image) => image,
                        ImageCompressionResult::NoSavings {
                            input_bytes,
                            candidate_bytes,
                        } => {
                            return Ok(Err(ImageSummary::NoSavings {
                                input_bytes,
                                candidate_bytes,
                            }));
                        }
                    }
                }
                ImageRequest::Target {
                    format,
                    bytes,
                    minimum_quality,
                    allow_resize,
                } => {
                    let encoding = match format {
                        TargetFormat::Jpeg => TargetEncoding::Jpeg,
                        TargetFormat::Webp => TargetEncoding::WebP(encoder.as_deref().ok_or(
                            raster_image::ImageJobError::Invalid("cwebp is unavailable."),
                        )?),
                    };
                    let settings = ImageTarget {
                        bytes,
                        minimum_quality,
                        allow_resize,
                        encoding,
                    };
                    return Ok(
                        match raster_image::compress_to_target(
                            &source, &target, settings, cancelled,
                        )? {
                            TargetResult::Saved {
                                image,
                                target,
                                quality,
                            } => Ok((image, Some(target), Some(quality))),
                            TargetResult::Original {
                                input_bytes,
                                target,
                                smallest_candidate,
                            } => Err(ImageSummary::TargetOriginal {
                                input_bytes,
                                target_bytes: target,
                                smallest_candidate,
                            }),
                        },
                    );
                }
            };
            Ok::<_, raster_image::ImageJobError>(Ok((image, None, None)))
        })();
        *jobs.image_cancel.lock().map_err(lock_error)? = None;
        let (image, target_bytes, quality) = match result.map_err(|error| error.to_string())? {
            Ok(result) => result,
            Err(summary) => return Ok(Some(summary)),
        };
        let actual_extension = format
            .file_extensions()
            .iter()
            .copied()
            .find(|extension| {
                image
                    .path
                    .extension()
                    .and_then(|suffix| suffix.to_str())
                    .is_some_and(|suffix| suffix.eq_ignore_ascii_case(extension))
            })
            .unwrap_or(extension);
        *jobs.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
            path: image.path.clone(),
            extension: Some(actual_extension),
        });
        Ok(Some(ImageSummary::Saved {
            path: image.path.to_string_lossy().into_owned(),
            format: extension,
            width: image.width,
            height: image.height,
            input_bytes: image.input_bytes,
            output_bytes: image.output_bytes,
            target_bytes,
            quality,
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn run_gif_job(
    app: &AppHandle,
    jobs: &PdfJobs,
    request: ImageRequest,
) -> Result<Option<ImageSummary>, String> {
    let (paths, kind) = {
        let selection = jobs.selection.lock().map_err(lock_error)?;
        (selection.paths.clone(), selection.kind)
    };
    *jobs.last_output.lock().map_err(lock_error)? = None;
    *jobs.last_saved_pdf.lock().map_err(lock_error)? = None;
    let cancel = Arc::new(AtomicBool::new(false));
    let cancelled = || cancel.load(Ordering::Acquire);
    match request {
        ImageRequest::GifCreate {
            order,
            delay_ms,
            plays,
        } => {
            if kind != Some(SourceKind::Image) || !(2..=120).contains(&paths.len()) {
                return Err("Choose 2 to 120 still images.".into());
            }
            let inputs = ordered_selection(&paths, &order)?;
            let Some(target) = app
                .dialog()
                .file()
                .set_title("Save animated GIF")
                .set_directory(inputs[0].parent().unwrap_or(&inputs[0]))
                .set_file_name("animation.gif")
                .add_filter("GIF", &["gif"])
                .blocking_save_file()
            else {
                return Ok(None);
            };
            let target = target.into_path().map_err(|error| error.to_string())?;
            let repeat = match plays {
                0 => raster_image::GifLoop::Forever,
                1 => raster_image::GifLoop::Once,
                total => raster_image::GifLoop::Additional(total - 1),
            };
            *jobs.image_cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
            let image = raster_image::create_gif(&inputs, &target, delay_ms, repeat, cancelled);
            *jobs.image_cancel.lock().map_err(lock_error)? = None;
            let image = image.map_err(|error| error.to_string())?;
            *jobs.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
                path: image.path.clone(),
                extension: Some("gif"),
            });
            Ok(Some(ImageSummary::Saved {
                path: image.path.to_string_lossy().into_owned(),
                format: "gif",
                width: image.width,
                height: image.height,
                input_bytes: image.input_bytes,
                output_bytes: image.output_bytes,
                target_bytes: None,
                quality: None,
            }))
        }
        ImageRequest::GifExtract => {
            let [source] = paths.as_slice() else {
                return Err("Choose one GIF animation.".into());
            };
            if kind != Some(SourceKind::Gif) {
                return Err("Choose one GIF animation.".into());
            }
            let Some(folder) = app
                .dialog()
                .file()
                .set_title("Choose where to save GIF frames")
                .set_directory(source.parent().unwrap_or(source))
                .blocking_pick_folder()
            else {
                return Ok(None);
            };
            let folder = folder.into_path().map_err(|error| error.to_string())?;
            let mut output_name = source.file_stem().unwrap_or_default().to_os_string();
            output_name.push("-frames");
            let target = folder.join(output_name);
            *jobs.image_cancel.lock().map_err(lock_error)? = Some(Arc::clone(&cancel));
            let output = raster_image::extract_gif_frames(source, &target, cancelled);
            *jobs.image_cancel.lock().map_err(lock_error)? = None;
            let output = output.map_err(|error| error.to_string())?;
            *jobs.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
                path: output.directory.clone(),
                extension: None,
            });
            Ok(Some(ImageSummary::Frames {
                path: output.directory.to_string_lossy().into_owned(),
                frames: output.frames,
                output_bytes: output.bytes,
            }))
        }
        _ => Err("Choose a GIF operation.".into()),
    }
}

#[tauri::command]
pub fn cancel_studio_image(jobs: State<'_, PdfJobs>) -> Result<bool, String> {
    let state = jobs.image_cancel.lock().map_err(lock_error)?;
    let Some(cancel) = state.as_ref() else {
        return Ok(false);
    };
    cancel.store(true, Ordering::Release);
    Ok(true)
}

#[tauri::command]
pub fn image_is_running(jobs: State<'_, PdfJobs>) -> Result<bool, String> {
    Ok(jobs.image_cancel.lock().map_err(lock_error)?.is_some())
}

#[tauri::command]
pub async fn select_saved_image(app: AppHandle) -> Result<Vec<SourceFile>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&jobs.interaction)?;
        let output = jobs
            .last_output
            .lock()
            .map_err(lock_error)?
            .clone()
            .filter(|item| {
                item.extension
                    .is_some_and(|extension| IMAGE_EXTENSIONS.contains(&extension))
            })
            .ok_or("There is no saved image to use.")?;
        let kind = if output.extension == Some("gif") {
            SourceKind::Gif
        } else {
            SourceKind::Image
        };
        replace_selection(&jobs, vec![output.path], Some(kind))
    })
    .await
    .map_err(|error| error.to_string())?
}
