#[path = "doc_jobs.rs"]
pub mod doc_jobs;

#[path = "audio_jobs.rs"]
pub mod audio_jobs;

#[path = "archive_jobs.rs"]
pub mod archive_jobs;
#[path = "data_jobs.rs"]
pub mod data_jobs;
#[path = "video_jobs.rs"]
pub mod video_jobs;

#[path = "image_jobs.rs"]
pub mod image_jobs;

use base64::{Engine, engine::general_purpose::STANDARD};
use bytecraft_core::{
    format::{FileFormat, PDF_IMAGE_FORMATS, detect},
    jobs::{JobId, JobOutcome, JobQueue, JobRequest, JobStage, Progress},
    pdf::{
        BatchOperation, BlankPages, ClockwiseRotation, CompressionMode, CompressionResult,
        CompressionTarget, CropMargins, DocumentPaper, DocumentRenderer, FormEdit, FormSignature,
        FormValue, ImageLayout, ImageOverlay, ImagePageOptions, MAX_IMAGES_PER_PDF,
        MAX_OVERLAY_IMAGE_BYTES, MetadataChange, MetadataField, OFFICE_EXTENSIONS, OcrEngines,
        OcrLanguage, OcrOptions, OptimizeOptions, OverlayFont, OverlayPosition, PageAlignment,
        PageEdge, PageFinishing, PageNumberFormat, PagePlacement, PageTextStyle, PdfError,
        PdfPrinting, PdfProtection, PdfResult, Qpdf, RasterExport, RasterFormat, RedactionArea,
        SplitMode, TextOverlay, WatermarkPlacement, is_document_path, is_office_path,
    },
    tools,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Seek, SeekFrom},
    num::{NonZeroU16, NonZeroU32, NonZeroU64, NonZeroUsize},
    ops::RangeInclusive,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime},
};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, State, Window, WindowEvent};
use tauri_plugin_dialog::DialogExt;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum SourceKind {
    Svg,
    Gif,
    Pdf,
    Image,
    Document,
    Office,
}

#[derive(Default)]
struct Selection {
    paths: Vec<PathBuf>,
    kind: Option<SourceKind>,
}

pub struct PdfJobs {
    selection: Mutex<Selection>,
    last_saved_pdf: Mutex<Option<PathBuf>>,
    last_output: Mutex<Option<SavedOutput>>,
    image_preview: AtomicBool,
    image_cancel: Mutex<Option<Arc<AtomicBool>>>,
    document_preview: Mutex<Option<Arc<AtomicBool>>>,
    pdf_previews: Mutex<PdfPreviews>,
    dropped: Mutex<Option<Result<Vec<PathBuf>, String>>>,
    queue: Mutex<(JobQueue, Option<JobId>)>,
    interaction: AtomicBool,
}

impl Default for PdfJobs {
    fn default() -> Self {
        Self {
            selection: Mutex::default(),
            dropped: Mutex::default(),
            last_saved_pdf: Mutex::default(),
            last_output: Mutex::default(),
            image_preview: AtomicBool::new(false),
            image_cancel: Mutex::default(),
            document_preview: Mutex::default(),
            pdf_previews: Mutex::default(),
            queue: Mutex::new((JobQueue::new(NonZeroUsize::MIN, NonZeroUsize::MIN), None)),
            interaction: AtomicBool::new(false),
        }
    }
}

#[derive(Clone)]
struct SavedOutput {
    path: PathBuf,
    extension: Option<&'static str>,
}

#[derive(Clone, Serialize)]
struct BatchProgress {
    completed: usize,
    total: usize,
    file: Option<String>,
}

struct Interaction<'a>(&'a AtomicBool);

impl<'a> Interaction<'a> {
    fn acquire(flag: &'a AtomicBool) -> Result<Self, String> {
        flag.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map_err(|_| "A PDF operation or file dialog is already open.".to_owned())?;
        Ok(Self(flag))
    }
}

impl Drop for Interaction<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompressionPreset {
    #[default]
    Lossless,
    Balanced,
    Strong,
    Custom {
        jpeg_quality: u8,
    },
}

impl From<CompressionPreset> for CompressionMode {
    fn from(value: CompressionPreset) -> Self {
        match value {
            CompressionPreset::Lossless => Self::Lossless,
            CompressionPreset::Balanced => Self::Balanced,
            CompressionPreset::Strong => Self::Strong,
            CompressionPreset::Custom { jpeg_quality } => Self::Custom { jpeg_quality },
        }
    }
}

#[derive(Deserialize)]
pub struct PlacementRequest {
    page: NonZeroU32,
    x: f64,
    y: f64,
    degrees: f64,
}

impl From<PlacementRequest> for OverlayPosition {
    fn from(value: PlacementRequest) -> Self {
        Self {
            page: value.page,
            x: value.x,
            y: value.y,
            degrees: value.degrees,
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontRequest {
    Sans,
    Serif,
    Mono,
}

impl From<FontRequest> for OverlayFont {
    fn from(value: FontRequest) -> Self {
        match value {
            FontRequest::Sans => Self::Sans,
            FontRequest::Serif => Self::Serif,
            FontRequest::Mono => Self::Mono,
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RasterRequest {
    Jpeg {
        quality: u8,
    },
    Png {
        transparent: bool,
    },
    Webp {
        quality: u8,
        lossless: bool,
        transparent: bool,
    },
}

#[derive(Clone, Copy, Deserialize)]
pub struct WatermarkRequest {
    x: f64,
    y: f64,
    degrees: f64,
    opacity: f64,
}

impl From<WatermarkRequest> for WatermarkPlacement {
    fn from(value: WatermarkRequest) -> Self {
        Self {
            x: value.x,
            y: value.y,
            degrees: value.degrees,
            opacity: value.opacity,
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlignmentRequest {
    Left,
    Center,
    Right,
}

impl From<AlignmentRequest> for PageAlignment {
    fn from(value: AlignmentRequest) -> Self {
        match value {
            AlignmentRequest::Left => Self::Left,
            AlignmentRequest::Center => Self::Center,
            AlignmentRequest::Right => Self::Right,
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberRequest {
    Decimal,
    TwoDigit,
    RomanUpper,
    RomanLower,
}

impl From<NumberRequest> for PageNumberFormat {
    fn from(value: NumberRequest) -> Self {
        match value {
            NumberRequest::Decimal => Self::Decimal,
            NumberRequest::TwoDigit => Self::TwoDigit,
            NumberRequest::RomanUpper => Self::RomanUpper,
            NumberRequest::RomanLower => Self::RomanLower,
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FinishRequest {
    HeaderFooter {
        header: String,
        footer: String,
        header_align: AlignmentRequest,
        footer_align: AlignmentRequest,
        margin_points: f64,
        font: FontRequest,
        size_points: f64,
    },
    PageNumbers {
        start: u32,
        format: NumberRequest,
        prefix: String,
        suffix: String,
        font: FontRequest,
        size_points: f64,
        alignment: AlignmentRequest,
        top: bool,
        margin_points: f64,
    },
    ImageWatermark {
        base64: String,
        width_fraction: f64,
        placement: WatermarkRequest,
    },
    TextWatermark {
        text: String,
        font: FontRequest,
        size_points: f64,
        color: [u8; 3],
        placement: WatermarkRequest,
    },
}

impl FinishRequest {
    fn tool_id(&self) -> &'static str {
        match self {
            Self::HeaderFooter { .. } => "pdf.header-footer",
            Self::PageNumbers { .. } => "pdf.add-page-numbers",
            Self::TextWatermark { .. } => "pdf.add-text-watermark",
            Self::ImageWatermark { .. } => "pdf.add-image-watermark",
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrintRequest {
    None,
    Low,
    Full,
}

impl From<PrintRequest> for PdfPrinting {
    fn from(value: PrintRequest) -> Self {
        match value {
            PrintRequest::None => Self::None,
            PrintRequest::Low => Self::Low,
            PrintRequest::Full => Self::Full,
        }
    }
}

#[derive(Deserialize)]
pub struct ProtectRequest {
    open_password: String,
    owner_password: String,
    printing: PrintRequest,
    allow_copy: bool,
    allow_changes: bool,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetadataKey {
    Title,
    Author,
    Subject,
    Keywords,
    Creator,
    Producer,
    Created,
    Modified,
}

impl From<MetadataKey> for MetadataField {
    fn from(key: MetadataKey) -> Self {
        match key {
            MetadataKey::Title => Self::Title,
            MetadataKey::Author => Self::Author,
            MetadataKey::Subject => Self::Subject,
            MetadataKey::Keywords => Self::Keywords,
            MetadataKey::Creator => Self::Creator,
            MetadataKey::Producer => Self::Producer,
            MetadataKey::Created => Self::Created,
            MetadataKey::Modified => Self::Modified,
        }
    }
}

#[derive(Deserialize)]
pub struct MetadataRequest {
    field: MetadataKey,
    value: Option<String>,
}

#[derive(Serialize)]
pub struct MetadataSummary {
    fields: [Option<String>; 8],
    has_xmp: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OcrRequest {
    English,
    Bangla,
    EnglishBangla,
}

impl From<OcrRequest> for OcrLanguage {
    fn from(value: OcrRequest) -> Self {
        match value {
            OcrRequest::English => Self::English,
            OcrRequest::Bangla => Self::Bangla,
            OcrRequest::EnglishBangla => Self::EnglishBangla,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum FormValueRequest {
    Text(String),
    Checked(bool),
}

#[derive(Deserialize)]
pub struct FormEditRequest {
    id: String,
    value: FormValueRequest,
}

#[derive(Deserialize)]
pub struct SignatureRequest {
    position: PlacementRequest,
    base64: String,
    width_fraction: f64,
}

#[derive(Serialize)]
pub struct FormFieldSummary {
    id: String,
    name: String,
    page: u32,
    value: FormValueRequest,
}

#[derive(Deserialize)]
pub struct RedactionRequest {
    page: NonZeroU32,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl From<RedactionRequest> for RedactionArea {
    fn from(value: RedactionRequest) -> Self {
        Self {
            page: value.page,
            x: value.x,
            y: value.y,
            width: value.width,
            height: value.height,
        }
    }
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BatchRequest {
    Compress,
    Watermark { text: String },
    ExportPng { dpi: u16 },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PdfAction {
    RemoveWatermark,
    Batch {
        effect: BatchRequest,
        order: Vec<usize>,
    },
    Redact {
        areas: Vec<RedactionRequest>,
    },
    FillSign {
        edits: Vec<FormEditRequest>,
        signature: Option<SignatureRequest>,
    },
    Ocr {
        ranges: Option<String>,
        dpi: u16,
        language: OcrRequest,
    },
    EditMetadata {
        changes: Vec<MetadataRequest>,
        remove_xmp: bool,
    },
    Unlock {
        password: String,
    },
    Protect {
        settings: ProtectRequest,
    },
    Finish {
        ranges: Option<String>,
        effect: FinishRequest,
    },
    Office,
    ExtractImages,
    ExportText {
        page_breaks: bool,
    },
    Raster {
        ranges: Option<String>,
        dpi: u16,
        format: RasterRequest,
    },
    AddImage {
        position: PlacementRequest,
        base64: String,
        width_fraction: f64,
    },
    AddText {
        position: PlacementRequest,
        text: String,
        font: FontRequest,
        size_points: f64,
        color: [u8; 3],
    },
    Document {
        paper: PaperRequest,
    },
    Images {
        order: Vec<usize>,
        width_points: f64,
        height_points: f64,
        margin_points: f64,
        fill: bool,
    },
    Merge {
        order: Vec<usize>,
    },
    Extract {
        ranges: String,
    },
    Remove {
        ranges: String,
    },
    Reorder {
        order: String,
    },
    Duplicate {
        ranges: String,
        after: u32,
    },
    Insert {
        order: Vec<usize>,
        ranges: Option<String>,
        after: u32,
    },
    InsertBlank {
        page: NonZeroU32,
        before: bool,
        width_points: f64,
        height_points: f64,
        count: NonZeroU16,
    },
    Reverse {
        range: Option<String>,
    },
    Rotate {
        degrees: u16,
        ranges: Option<String>,
    },
    Crop {
        left: f64,
        top: f64,
        right: f64,
        bottom: f64,
        ranges: Option<String>,
    },
    Resize {
        width_points: f64,
        height_points: f64,
        ranges: Option<String>,
    },
    SplitEvery {
        pages: NonZeroU32,
    },
    SplitRanges {
        ranges: String,
    },
    Optimize {
        fast_web_view: bool,
        remove_metadata: bool,
    },
    TargetCompression {
        target_bytes: NonZeroU64,
        minimum_jpeg_quality: Option<u8>,
    },
    Compress {
        #[serde(default)]
        mode: CompressionPreset,
    },
}

enum Operation {
    RemoveWatermark,
    Batch {
        effect: BatchRequest,
        program: Option<PathBuf>,
    },
    Redact(Vec<RedactionArea>, PathBuf),
    FillSign {
        edits: Vec<FormEditRequest>,
        signature: Option<(OverlayPosition, Vec<u8>, f64, PathBuf)>,
    },

    Ocr {
        ranges: Option<Vec<RangeInclusive<u32>>>,
        dpi: u16,
        language: OcrLanguage,
        renderer: PathBuf,
        extractor: PathBuf,
        tesseract: PathBuf,
    },

    EditMetadata(Vec<MetadataRequest>, bool),
    Unlock(String),
    Protect(ProtectRequest),
    Finish {
        ranges: Option<Vec<RangeInclusive<u32>>>,
        effect: FinishRequest,
        browser: PathBuf,
    },
    Office {
        converter: PathBuf,
    },
    ExtractImages {
        extractor: PathBuf,
    },
    ExportText {
        page_breaks: bool,
        extractor: PathBuf,
    },
    Raster {
        ranges: Option<Vec<RangeInclusive<u32>>>,
        dpi: u16,
        format: RasterFormat,
        renderer: PathBuf,
    },
    AddImage {
        position: OverlayPosition,
        bytes: Vec<u8>,
        width_fraction: f64,
        browser: PathBuf,
    },
    AddText {
        position: OverlayPosition,
        text: String,
        font: OverlayFont,
        size_points: f64,
        color: [u8; 3],
        browser: PathBuf,
    },
    Images(ImagePageOptions),
    Document {
        paper: DocumentPaper,
        browser: PathBuf,
        mermaid: Option<String>,
    },
    Merge,
    Extract(Vec<RangeInclusive<u32>>),
    Remove(Vec<RangeInclusive<u32>>),
    Reorder(Vec<u32>),
    Duplicate(Vec<RangeInclusive<u32>>, u32),
    Insert(Option<Vec<RangeInclusive<u32>>>, u32),
    InsertBlank(BlankPages, PagePlacement),
    Reverse(Option<RangeInclusive<u32>>),
    Rotate(ClockwiseRotation, Option<Vec<RangeInclusive<u32>>>),
    Crop(CropMargins, Option<Vec<RangeInclusive<u32>>>),
    Resize(f64, f64, Option<Vec<RangeInclusive<u32>>>),
    SplitEvery(NonZeroU32),
    SplitRanges(Vec<RangeInclusive<u32>>),
    Optimize(OptimizeOptions),
    TargetCompression(CompressionTarget),
    Compress(CompressionMode),
}

#[derive(Serialize)]
pub struct SourceFile {
    kind: SourceKind,
    name: String,
    bytes: u64,
    reader_key: Option<String>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResultSummary {
    Saved {
        path: String,
        pages: u32,
        output_bytes: u64,
        compressed_from: Option<u64>,
        jpeg_quality: Option<u8>,
        target_bytes: Option<u64>,
    },
    NoSavings {
        input_bytes: u64,
        target_bytes: Option<u64>,
    },
    Protected {
        path: String,
        pages: u32,
        output_bytes: u64,
    },
    Text {
        path: String,
        output_bytes: u64,
    },
    Files {
        path: String,
        files: usize,
        output_bytes: u64,
    },
    Split {
        path: String,
        parts: usize,
        output_bytes: u64,
    },
}

impl ResultSummary {
    fn saved(result: PdfResult, compressed_from: Option<u64>) -> Self {
        Self::saved_with_quality(result, compressed_from, None, None)
    }

    fn saved_with_quality(
        result: PdfResult,
        compressed_from: Option<u64>,
        jpeg_quality: Option<u8>,
        target_bytes: Option<u64>,
    ) -> Self {
        Self::Saved {
            path: result.path.to_string_lossy().into_owned(),
            pages: result.pages,
            output_bytes: result.output_bytes,
            compressed_from,
            jpeg_quality,
            target_bytes,
        }
    }

    fn compression(result: CompressionResult, target_bytes: Option<u64>) -> Self {
        match result {
            CompressionResult::Compressed {
                pdf,
                input_bytes,
                jpeg_quality,
                ..
            } => Self::saved_with_quality(pdf, Some(input_bytes), jpeg_quality, target_bytes),
            CompressionResult::NoSavings { input_bytes, .. } => Self::NoSavings {
                input_bytes,
                target_bytes,
            },
        }
    }
}

#[tauri::command]
pub async fn pick_pdfs(app: AppHandle) -> Result<Option<Vec<SourceFile>>, String> {
    pick_sources(app, SourceKind::Pdf).await
}

#[tauri::command]
pub async fn pick_images(app: AppHandle) -> Result<Option<Vec<SourceFile>>, String> {
    pick_sources(app, SourceKind::Image).await
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperRequest {
    A4,
    Letter,
}

impl From<PaperRequest> for DocumentPaper {
    fn from(paper: PaperRequest) -> Self {
        match paper {
            PaperRequest::A4 => Self::A4,
            PaperRequest::Letter => Self::Letter,
        }
    }
}

fn document_bundle(app: &AppHandle) -> Option<String> {
    let bundle = app
        .asset_resolver()
        .get("document-renderer/mermaid.min.js".into())
        .map(|asset| asset.bytes);
    #[cfg(debug_assertions)]
    let bundle = bundle.or_else(|| {
        fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../frontend/public/document-renderer/mermaid.min.js"),
        )
        .ok()
    });
    bundle.and_then(|bytes| String::from_utf8(bytes).ok())
}

#[tauri::command]
pub async fn preview_document_pdf(
    app: AppHandle,
    paper: PaperRequest,
) -> Result<tauri::ipc::Response, String> {
    let jobs = app.state::<PdfJobs>();
    let cancellation = Arc::new(AtomicBool::new(false));
    {
        let mut slot = jobs.document_preview.lock().map_err(lock_error)?;
        if slot.is_some() {
            return Err("A layout preview is still running.".into());
        }
        *slot = Some(Arc::clone(&cancellation));
    }
    let worker_app = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let jobs = worker_app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&jobs.interaction)?;
        let source = {
            let selection = jobs.selection.lock().map_err(lock_error)?;
            match selection.paths.as_slice() {
                [file] if selection.kind == Some(SourceKind::Document) => file.clone(),
                _ => return Err("Choose one HTML, Markdown, or TXT document.".into()),
            }
        };
        configured_qpdf()?
            .preview_document(
                &source,
                paper.into(),
                DocumentRenderer {
                    executable: &find_document_browser()?,
                    mermaid: document_bundle(&worker_app).as_deref(),
                },
                || cancellation.load(Ordering::Acquire),
            )
            .map(tauri::ipc::Response::new)
            .map_err(|error| error.to_string())
    })
    .await;
    *jobs.document_preview.lock().map_err(lock_error)? = None;
    result.map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn cancel_document_preview(jobs: State<'_, PdfJobs>) -> Result<(), String> {
    if let Some(cancel) = jobs.document_preview.lock().map_err(lock_error)?.as_ref() {
        cancel.store(true, Ordering::Release);
    }
    Ok(())
}

#[tauri::command]
pub async fn pick_document(app: AppHandle) -> Result<Option<Vec<SourceFile>>, String> {
    pick_conversion_source(
        app,
        SourceKind::Document,
        "HTML, Markdown, or text",
        &["html", "htm", "md", "markdown", "txt"],
    )
    .await
}

#[tauri::command]
pub async fn pick_office(app: AppHandle) -> Result<Option<Vec<SourceFile>>, String> {
    pick_conversion_source(
        app,
        SourceKind::Office,
        "Office documents",
        OFFICE_EXTENSIONS,
    )
    .await
}

async fn pick_conversion_source(
    app: AppHandle,
    kind: SourceKind,
    label: &'static str,
    extensions: &'static [&'static str],
) -> Result<Option<Vec<SourceFile>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&jobs.interaction)?;
        let file = app
            .dialog()
            .file()
            .add_filter(label, extensions)
            .blocking_pick_file();
        file.map(|file| {
            let path = file.into_path().map_err(|error| error.to_string())?;
            replace_selection(&jobs, vec![path], Some(kind))
        })
        .transpose()
    })
    .await
    .map_err(|error| error.to_string())?
}

fn office_program() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("BYTECRAFT_SOFFICE").map(PathBuf::from) {
        if path.is_absolute() && path.is_file() {
            return Ok(path);
        }
        return Err(
            "Set BYTECRAFT_SOFFICE to the absolute path of the LibreOffice executable.".into(),
        );
    }
    #[cfg(windows)]
    let candidates = ["ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|folder| PathBuf::from(folder).join(r"LibreOffice\program\soffice.com"));
    #[cfg(not(windows))]
    let candidates = [
        "/usr/bin/soffice",
        "/usr/local/bin/soffice",
        "/usr/bin/libreoffice",
    ]
    .into_iter()
    .map(PathBuf::from);
    candidates
        .into_iter()
        .find(|path| path.is_absolute() && path.is_file())
        .ok_or_else(|| {
            "Install LibreOffice or set BYTECRAFT_SOFFICE to its executable path.".into()
        })
}

fn ocr_program() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("BYTECRAFT_TESSERACT").map(PathBuf::from) {
        if path.is_absolute() && path.is_file() {
            return Ok(path);
        }
        return Err("Set BYTECRAFT_TESSERACT to the absolute path of Tesseract.".into());
    }
    #[cfg(windows)]
    let candidates = ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|path| {
            PathBuf::from(path)
                .join("Tesseract-OCR")
                .join("tesseract.exe")
        });
    #[cfg(not(windows))]
    let candidates = ["/usr/bin/tesseract", "/usr/local/bin/tesseract"]
        .into_iter()
        .map(PathBuf::from);
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| {
            "Install Tesseract and its language data, or set BYTECRAFT_TESSERACT.".into()
        })
}

fn poppler_program(name: &str) -> Result<PathBuf, String> {
    let filename = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    if let Some(directory) = std::env::var_os("BYTECRAFT_POPPLER").map(PathBuf::from) {
        let executable = directory.join(&filename);
        if directory.is_absolute() && executable.is_file() {
            return Ok(executable);
        }
        return Err(format!(
            "Set BYTECRAFT_POPPLER to the absolute folder containing {filename}."
        ));
    }
    #[cfg(not(windows))]
    for folder in ["/usr/bin", "/usr/local/bin"] {
        let path = PathBuf::from(folder).join(&filename);
        if path.is_file() {
            return Ok(path);
        }
    }
    Err(format!(
        "Install Poppler utilities and set BYTECRAFT_POPPLER to the folder containing {filename}."
    ))
}

fn webp_program() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("BYTECRAFT_CWEBP").map(PathBuf::from) {
        if path.is_absolute() && path.is_file() {
            return Ok(path);
        }
        return Err("Set BYTECRAFT_CWEBP to the absolute path of cwebp.".into());
    }
    #[cfg(not(windows))]
    for path in ["/usr/bin/cwebp", "/usr/local/bin/cwebp"] {
        let executable = PathBuf::from(path);
        if executable.is_file() {
            return Ok(executable);
        }
    }
    Err("Install the cwebp encoder and set BYTECRAFT_CWEBP to its absolute path.".into())
}

fn find_document_browser() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("BYTECRAFT_CHROMIUM").map(PathBuf::from) {
        if path.is_absolute() && path.is_file() {
            return Ok(path);
        }
        return Err(
            "Set BYTECRAFT_CHROMIUM to the absolute path of your browser executable.".into(),
        );
    }
    #[cfg(windows)]
    let candidates = ["ProgramFiles(x86)", "ProgramFiles", "LocalAppData"]
        .into_iter()
        .filter_map(std::env::var_os)
        .flat_map(|folder| {
            [
                PathBuf::from(&folder).join(r"Microsoft\Edge\Application\msedge.exe"),
                PathBuf::from(folder).join(r"Google\Chrome\Application\chrome.exe"),
            ]
        });
    #[cfg(not(windows))]
    let candidates = [
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
        "/usr/bin/microsoft-edge",
        "/usr/bin/microsoft-edge-stable",
        "/snap/bin/chromium",
    ]
    .into_iter()
    .map(PathBuf::from);
    candidates.into_iter().find(|path| path.is_absolute() && path.is_file()).ok_or_else(||
        "Install Chromium, Chrome, or Edge to render this PDF operation. For a custom installation, set BYTECRAFT_CHROMIUM.".into())
}

async fn pick_sources(app: AppHandle, kind: SourceKind) -> Result<Option<Vec<SourceFile>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&jobs.interaction)?;
        let dialog = app.dialog().file();
        let dialog = match kind {
            SourceKind::Pdf => dialog.add_filter("PDF", &["pdf"]),
            SourceKind::Image => dialog.add_filter(
                "Images",
                &["png", "jpg", "jpeg", "webp", "bmp", "tiff", "tif"],
            ),
            SourceKind::Office | SourceKind::Document | SourceKind::Svg | SourceKind::Gif => {
                unreachable!("documents use the single-file picker")
            }
        };
        let Some(files) = dialog.blocking_pick_files() else {
            return Ok(None);
        };
        let paths = files
            .into_iter()
            .map(|file| file.into_path().map_err(|error| error.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        replace_selection(&jobs, paths, Some(kind)).map(Some)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn replace_selection(
    jobs: &PdfJobs,
    paths: Vec<PathBuf>,
    mut kind: Option<SourceKind>,
) -> Result<Vec<SourceFile>, String> {
    let mut names = Vec::with_capacity(paths.len());
    for path in &paths {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        let metadata = fs::metadata(path).map_err(|error| format!("{name}: {error}"))?;
        if !metadata.is_file() {
            return Err(format!("{name} is not a regular file."));
        }
        let found = if is_document_path(path) {
            SourceKind::Document
        } else if bytecraft_core::raster_image::is_svg(path) {
            SourceKind::Svg
        } else if is_office_path(path) {
            SourceKind::Office
        } else {
            let file = File::open(path).map_err(|error| format!("{name}: {error}"))?;
            let detection = detect(file, Some(path)).map_err(|error| format!("{name}: {error}"))?;
            match detection.format {
                Some(FileFormat::Pdf) => SourceKind::Pdf,
                Some(FileFormat::Gif) => SourceKind::Gif,
                Some(format) if PDF_IMAGE_FORMATS.contains(&format) => SourceKind::Image,
                _ => {
                    return Err(format!(
                        "{name} is not a recognized PDF, supported image, Office document, or HTML, Markdown, or TXT file."
                    ));
                }
            }
        };
        if kind.get_or_insert(found) != &found {
            return Err("Choose one file type per selection.".to_owned());
        }
        names.push(SourceFile {
            kind: found,
            name: name.into_owned(),
            bytes: metadata.len(),
            reader_key: if found == SourceKind::Pdf {
                let mut key = DefaultHasher::new();
                path.canonicalize()
                    .unwrap_or_else(|_| path.clone())
                    .hash(&mut key);
                metadata.len().hash(&mut key);
                metadata.modified().ok().hash(&mut key);
                Some(format!("{:016x}", key.finish()))
            } else {
                None
            },
        });
    }
    if matches!(
        kind,
        Some(SourceKind::Document | SourceKind::Office | SourceKind::Svg | SourceKind::Gif)
    ) && paths.len() != 1
    {
        return Err("Choose one document at a time.".into());
    }
    if kind == Some(SourceKind::Image) && paths.len() > MAX_IMAGES_PER_PDF {
        return Err(format!(
            "Choose up to {MAX_IMAGES_PER_PDF} images at a time."
        ));
    }
    *jobs.last_saved_pdf.lock().map_err(lock_error)? = None;
    *jobs.last_output.lock().map_err(lock_error)? = None;
    *jobs.selection.lock().map_err(lock_error)? = Selection { paths, kind };
    Ok(names)
}

// Only the native window can supply paths. The renderer consumes an already received drop.
pub fn file_drop(window: &Window, event: &WindowEvent) {
    let WindowEvent::DragDrop(event) = event else {
        return;
    };
    let phase = match event {
        DragDropEvent::Enter { paths, .. } if !paths.is_empty() => "enter",
        DragDropEvent::Leave => "leave",
        DragDropEvent::Drop { paths, .. } if !paths.is_empty() => {
            let jobs = window.state::<PdfJobs>();
            if jobs.interaction.load(Ordering::Acquire) {
                "leave"
            } else if let Ok(mut dropped) = jobs.dropped.lock() {
                *dropped = Some(if paths.len() > 256 {
                    Err("Drop up to 256 files at a time.".to_owned())
                } else {
                    Ok(paths.clone())
                });
                "drop"
            } else {
                "leave"
            }
        }
        _ => return,
    };
    let _ = window.emit_to(window.label(), "studio-file-drag", phase);
}

#[tauri::command]
pub async fn take_pdf_drop(app: AppHandle) -> Result<Option<Vec<SourceFile>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&jobs.interaction)?;
        let pending = jobs
            .dropped
            .lock()
            .map_err(lock_error)?
            .take()
            .transpose()?;
        pending
            .map(|paths| replace_selection(&jobs, paths, None))
            .transpose()
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn clear_pdf_selection(jobs: State<'_, PdfJobs>) -> Result<(), String> {
    let _interaction = Interaction::acquire(&jobs.interaction)?;
    *jobs.last_saved_pdf.lock().map_err(lock_error)? = None;
    *jobs.last_output.lock().map_err(lock_error)? = None;
    *jobs.selection.lock().map_err(lock_error)? = Selection::default();
    Ok(())
}

#[tauri::command]
pub async fn select_saved_pdf(app: AppHandle) -> Result<Vec<SourceFile>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&jobs.interaction)?;
        let path = jobs
            .last_saved_pdf
            .lock()
            .map_err(lock_error)?
            .clone()
            .ok_or_else(|| "There is no saved PDF to use.".to_owned())?;
        replace_selection(&jobs, vec![path], Some(SourceKind::Pdf))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn open_pdf_output(jobs: State<'_, PdfJobs>, containing_folder: bool) -> Result<(), String> {
    let _interaction = Interaction::acquire(&jobs.interaction)?;
    let output = jobs
        .last_output
        .lock()
        .map_err(lock_error)?
        .clone()
        .ok_or("There is no saved output to open.")?;
    let metadata = fs::symlink_metadata(&output.path).map_err(|error| error.to_string())?;
    if !output.path.is_absolute()
        || (metadata.is_dir() && output.extension.is_some())
        || (metadata.is_file() && output.extension.is_none())
        || !(metadata.is_file() || metadata.is_dir())
    {
        return Err("The saved output is no longer available at its original location.".into());
    }
    let folder = containing_folder && metadata.is_file();
    let target = if folder {
        output
            .path
            .parent()
            .ok_or("The output folder could not be found.")?
    } else {
        if let Some(extension) = output.extension
            && !output
                .path
                .extension()
                .and_then(|name| name.to_str())
                .is_some_and(|found| found.eq_ignore_ascii_case(extension))
        {
            return Err(format!(
                "Show the file in its folder to inspect its extension. Expected .{extension}."
            ));
        }
        &output.path
    };
    open_local_output(target)
}

pub(crate) fn open_local_output(target: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    let mut opener = Command::new(
        std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .filter(|root| root.is_absolute())
            .ok_or("Windows File Explorer is unavailable.")?
            .join("explorer.exe"),
    );
    #[cfg(not(windows))]
    let mut opener = if std::path::Path::new("/usr/bin/xdg-open").is_file() {
        Command::new("/usr/bin/xdg-open")
    } else {
        let mut opener = Command::new("/usr/bin/gio");
        opener.arg("open");
        opener
    };
    let mut child = opener
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("Could not open the saved output: {error}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        let _ = child.wait();
    });
    Ok(())
}

const MAX_PREVIEW_BYTES: u64 = 32 * 1024 * 1024;
const MAX_RANGE_BYTES: u64 = 1024 * 1024;

#[derive(Default)]
struct PdfPreviews {
    next_id: u32,
    files: HashMap<u32, Arc<Mutex<PreviewFile>>>,
}

struct PreviewFile {
    file: File,
    length: u64,
    modified: SystemTime,
}

#[derive(Serialize)]
pub struct PdfPreviewSource {
    id: u32,
    length: u64,
}

#[tauri::command]
pub async fn open_pdf_preview(
    app: AppHandle,
    index: Option<usize>,
) -> Result<PdfPreviewSource, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let path = {
            let selection = jobs.selection.lock().map_err(lock_error)?;
            match (index, selection.paths.as_slice()) {
                (None, [path]) => Some(path),
                (Some(index), [_, _]) => selection.paths.get(index),
                _ => None,
            }
            .filter(|_| selection.kind == Some(SourceKind::Pdf))
            .cloned()
            .ok_or("Choose the required PDF files to preview.")?
        };
        let path = path.canonicalize().map_err(|error| error.to_string())?;
        if !path.is_file() {
            return Err("Select a regular file to preview.".to_owned());
        }
        let mut file = File::open(&path).map_err(|error| error.to_string())?;
        let metadata = file.metadata().map_err(|error| error.to_string())?;
        if !metadata.is_file() {
            return Err("Select a regular file to preview.".to_owned());
        }
        let length = metadata.len();
        if length > MAX_PREVIEW_BYTES {
            return Err("Preview supports PDFs up to 32 MiB. You can still use the editing tools.".to_owned());
        }
        if !matches!(detect(&mut file, Some(&path)), Ok(detection) if detection.format == Some(FileFormat::Pdf)) {
            return Err("The selected file is not a recognized PDF.".to_owned());
        }
        let modified = metadata.modified().map_err(|error| error.to_string())?;
        let mut previews = jobs.pdf_previews.lock().map_err(lock_error)?;
        if previews.files.len() >= 8 {
            return Err("Close a PDF preview before opening another.".to_owned());
        }
        let id = previews.next_id;
        previews.next_id = id.checked_add(1).ok_or("Restart ByteCraft to open another PDF preview.")?;
        previews.files.insert(id, Arc::new(Mutex::new(PreviewFile { file, length, modified })));
        Ok(PdfPreviewSource { id, length })
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn read_pdf_preview(
    app: AppHandle,
    id: u32,
    begin: u64,
    end: u64,
) -> Result<tauri::ipc::Response, String> {
    let size = end
        .checked_sub(begin)
        .filter(|n| (1..=MAX_RANGE_BYTES).contains(n))
        .ok_or("Invalid PDF preview range.")?;
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let preview = jobs
            .pdf_previews
            .lock()
            .map_err(lock_error)?
            .files
            .get(&id)
            .cloned()
            .ok_or("The PDF preview is closed.")?;
        let mut preview = preview.lock().map_err(lock_error)?;
        if end > preview.length {
            return Err("Invalid PDF preview range.".to_owned());
        }
        let metadata = preview.file.metadata().map_err(|error| error.to_string())?;
        if metadata.len() != preview.length || metadata.modified().ok() != Some(preview.modified) {
            return Err("The PDF changed. Reopen the preview.".to_owned());
        }
        let mut bytes = vec![0; size as usize];
        preview
            .file
            .seek(SeekFrom::Start(begin))
            .and_then(|_| preview.file.read_exact(&mut bytes))
            .map_err(|error| error.to_string())?;
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn close_pdf_preview(jobs: State<'_, PdfJobs>, id: u32) -> Result<(), String> {
    jobs.pdf_previews
        .lock()
        .map_err(lock_error)?
        .files
        .remove(&id);
    Ok(())
}

pub(crate) fn configured_qpdf() -> Result<Qpdf, String> {
    let executable = std::env::var_os("BYTECRAFT_QPDF")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| {
            "Set BYTECRAFT_QPDF to the absolute path of your QPDF executable.".to_owned()
        })?;
    Qpdf::new(&executable, Duration::from_secs(120))
        .map_err(|error| format!("Could not open QPDF: {error}"))
}

#[tauri::command]
pub async fn read_pdf_form(app: AppHandle) -> Result<Vec<FormFieldSummary>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let path = {
            let selection = jobs.selection.lock().map_err(lock_error)?;
            match selection.paths.as_slice() {
                [path] if selection.kind == Some(SourceKind::Pdf) => path.clone(),
                _ => return Err("Select one PDF form.".into()),
            }
        };
        let fields = configured_qpdf()?
            .form_fields(&path, || false)
            .map_err(|error| error.to_string())?;
        Ok(fields
            .into_iter()
            .map(|field| FormFieldSummary {
                id: field.id,
                name: field.name,
                page: field.page,
                value: match field.value {
                    FormValue::Text(value) => FormValueRequest::Text(value),
                    FormValue::Checked(value) => FormValueRequest::Checked(value),
                },
            })
            .collect())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn read_pdf_metadata(app: AppHandle) -> Result<MetadataSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&jobs.interaction)?;
        let path = {
            let selection = jobs.selection.lock().map_err(lock_error)?;
            let [path] = selection.paths.as_slice() else {
                return Err("Select one PDF to inspect.".into());
            };
            if selection.kind != Some(SourceKind::Pdf) {
                return Err("Select one PDF to inspect.".into());
            }
            path.clone()
        };
        let metadata = configured_qpdf()?
            .read_metadata(&path, || false)
            .map_err(|error| error.to_string())?;
        Ok(MetadataSummary {
            fields: metadata.fields,
            has_xmp: metadata.has_xmp,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn run_pdf(app: AppHandle, action: PdfAction) -> Result<Option<ResultSummary>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let jobs = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&jobs.interaction)?;
        *jobs.last_saved_pdf.lock().map_err(lock_error)? = None;
        *jobs.last_output.lock().map_err(lock_error)? = None;
        let selection = {
            let selected = jobs.selection.lock().map_err(lock_error)?;
            let (expected, hint) = match action {
                PdfAction::Images { .. } => (SourceKind::Image, "Choose images for this tool."),
                PdfAction::Office => (SourceKind::Office, "Choose one Office document."),
                PdfAction::Document { .. } => (
                    SourceKind::Document,
                    "Choose one HTML, Markdown, or TXT document.",
                ),
                _ => (SourceKind::Pdf, "Choose PDFs for this tool."),
            };
            if selected.kind.is_some_and(|kind| kind != expected) {
                return Err(hint.into());
            }
            selected.paths.clone()
        };
        let (tool, inputs, operation, output_name) = match action {
            PdfAction::RemoveWatermark => {
                if selection.len() != 1 {
                    return Err("Select one PDF.".into());
                }
                (
                    "pdf.remove-watermark",
                    selection,
                    Operation::RemoveWatermark,
                    "watermark-removed.pdf",
                )
            }
            PdfAction::Batch { effect, order } => {
                if !(2..=32).contains(&selection.len()) {
                    return Err("Choose 2 to 32 PDFs.".into());
                }
                let program = match effect {
                    BatchRequest::Compress => None,
                    BatchRequest::Watermark { .. } => Some(find_document_browser()?),
                    BatchRequest::ExportPng { .. } => Some(poppler_program("pdftocairo")?),
                };
                (
                    "pdf.batch",
                    ordered_selection(&selection, &order)?,
                    Operation::Batch { effect, program },
                    "-batch",
                )
            }
            PdfAction::Redact { areas } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to redact.".into());
                }
                let areas = areas.into_iter().map(RedactionArea::from).collect();
                (
                    "pdf.redact",
                    selection,
                    Operation::Redact(areas, poppler_program("pdftocairo")?),
                    "redacted.pdf",
                )
            }

            PdfAction::FillSign { edits, signature } => {
                if selection.len() != 1 {
                    return Err("Select one PDF form.".into());
                }
                let signature = signature
                    .map(|signature| {
                        if signature.base64.len() > MAX_OVERLAY_IMAGE_BYTES.div_ceil(3) * 4 {
                            return Err("Choose a signature image up to 8 MiB.".to_owned());
                        }
                        let bytes = STANDARD
                            .decode(signature.base64)
                            .map_err(|_| "Invalid signature image.".to_owned())?;
                        Ok((
                            signature.position.into(),
                            bytes,
                            signature.width_fraction,
                            find_document_browser()?,
                        ))
                    })
                    .transpose()?;
                (
                    "pdf.fill-sign",
                    selection,
                    Operation::FillSign { edits, signature },
                    "filled-and-signed.pdf",
                )
            }

            PdfAction::Ocr {
                ranges,
                dpi,
                language,
            } => {
                if selection.len() != 1 {
                    return Err("Select one PDF for OCR.".into());
                }
                (
                    "pdf.ocr",
                    selection,
                    Operation::Ocr {
                        ranges: ranges.as_deref().map(parse_ranges).transpose()?,
                        dpi,
                        language: language.into(),
                        renderer: poppler_program("pdftocairo")?,
                        extractor: poppler_program("pdftotext")?,
                        tesseract: ocr_program()?,
                    },
                    "searchable.pdf",
                )
            }

            PdfAction::EditMetadata {
                changes,
                remove_xmp,
            } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to update its metadata.".into());
                }
                (
                    "pdf.metadata-manager",
                    selection,
                    Operation::EditMetadata(changes, remove_xmp),
                    "metadata-updated.pdf",
                )
            }

            PdfAction::Unlock { password } => {
                if selection.len() != 1 {
                    return Err("Select one protected PDF to unlock.".into());
                }
                (
                    "pdf.unlock",
                    selection,
                    Operation::Unlock(password),
                    "unlocked.pdf",
                )
            }

            PdfAction::Protect { settings } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to protect.".into());
                }
                (
                    "pdf.protect",
                    selection,
                    Operation::Protect(settings),
                    "protected.pdf",
                )
            }

            PdfAction::Finish { ranges, effect } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to finish.".into());
                }
                (
                    effect.tool_id(),
                    selection,
                    Operation::Finish {
                        ranges: ranges.as_deref().map(parse_ranges).transpose()?,
                        effect,
                        browser: find_document_browser()?,
                    },
                    "finished.pdf",
                )
            }

            PdfAction::Office => {
                if selection.len() != 1 {
                    return Err("Choose one Office document.".into());
                }
                (
                    "pdf.office",
                    selection,
                    Operation::Office {
                        converter: office_program()?,
                    },
                    "office-document.pdf",
                )
            }

            PdfAction::ExtractImages => {
                if selection.len() != 1 {
                    return Err("Select one PDF to extract its images.".into());
                }
                (
                    "pdf.extract-pdf-images",
                    selection,
                    Operation::ExtractImages {
                        extractor: poppler_program("pdfimages")?,
                    },
                    "-images",
                )
            }

            PdfAction::ExportText { page_breaks } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to extract its text.".into());
                }
                (
                    "pdf.text",
                    selection,
                    Operation::ExportText {
                        page_breaks,
                        extractor: poppler_program("pdftotext")?,
                    },
                    "extracted.txt",
                )
            }

            PdfAction::Raster {
                ranges,
                dpi,
                format,
            } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to export its pages.".into());
                }
                let (tool, suffix, format) = match format {
                    RasterRequest::Jpeg { quality } => {
                        ("pdf.jpg", "-jpg", RasterFormat::Jpeg { quality })
                    }
                    RasterRequest::Png { transparent } => {
                        ("pdf.png", "-png", RasterFormat::Png { transparent })
                    }
                    RasterRequest::Webp {
                        quality,
                        lossless,
                        transparent,
                    } => (
                        "pdf.webp",
                        "-webp",
                        RasterFormat::Webp {
                            quality,
                            lossless,
                            transparent,
                            encoder: webp_program()?,
                        },
                    ),
                };
                (
                    tool,
                    selection,
                    Operation::Raster {
                        ranges: ranges.as_deref().map(parse_ranges).transpose()?,
                        dpi,
                        format,
                        renderer: poppler_program("pdftocairo")?,
                    },
                    suffix,
                )
            }
            PdfAction::AddImage {
                position,
                base64,
                width_fraction,
            } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to place an image.".into());
                }
                if base64.len() > MAX_OVERLAY_IMAGE_BYTES.div_ceil(3) * 4 {
                    return Err("Choose an image up to 8 MiB.".into());
                }
                let bytes = STANDARD
                    .decode(base64)
                    .map_err(|_| "Invalid image data.".to_owned())?;
                (
                    "pdf.add-image-to",
                    selection,
                    Operation::AddImage {
                        position: position.into(),
                        bytes,
                        width_fraction,
                        browser: find_document_browser()?,
                    },
                    "with-image.pdf",
                )
            }

            PdfAction::AddText {
                position,
                text,
                font,
                size_points,
                color,
            } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to place text.".into());
                }
                (
                    "pdf.add-text-to",
                    selection,
                    Operation::AddText {
                        position: position.into(),
                        text,
                        font: font.into(),
                        size_points,
                        color,
                        browser: find_document_browser()?,
                    },
                    "with-text.pdf",
                )
            }

            PdfAction::Document { paper } => {
                if selection.len() != 1 {
                    return Err("Choose one HTML, Markdown, or TXT document.".into());
                }
                let browser = find_document_browser()?;
                let mermaid = document_bundle(&app);
                (
                    "pdf.html-markdown-txt",
                    selection,
                    Operation::Document {
                        paper: paper.into(),
                        browser,
                        mermaid,
                    },
                    "document.pdf",
                )
            }
            PdfAction::Images {
                order,
                width_points,
                height_points,
                margin_points,
                fill,
            } => (
                "pdf.images",
                ordered_selection(&selection, &order)?,
                Operation::Images(ImagePageOptions {
                    width_points,
                    height_points,
                    margin_points,
                    layout: if fill {
                        ImageLayout::Fill
                    } else {
                        ImageLayout::Fit
                    },
                }),
                "images.pdf",
            ),
            PdfAction::Merge { order } => (
                "pdf.merge",
                order_inputs(&selection, &order)?,
                Operation::Merge,
                "merged.pdf",
            ),
            PdfAction::Extract { ranges } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to extract pages.".to_owned());
                }
                (
                    "pdf.extract-pdf-pages",
                    selection,
                    Operation::Extract(parse_ranges(&ranges)?),
                    "extracted.pdf",
                )
            }
            PdfAction::Remove { ranges } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to remove pages.".to_owned());
                }
                (
                    "pdf.remove-pdf-pages",
                    selection,
                    Operation::Remove(parse_ranges(&ranges)?),
                    "pages-removed.pdf",
                )
            }
            PdfAction::Reorder { order } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to reorder pages.".to_owned());
                }
                let order = order
                    .split(',')
                    .map(|page| {
                        page.trim()
                            .parse::<NonZeroU32>()
                            .map(NonZeroU32::get)
                            .map_err(|_| {
                                "Enter the full page order, for example 3, 1, 2.".to_owned()
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                (
                    "pdf.reorder-pdf-pages",
                    selection,
                    Operation::Reorder(order),
                    "reordered.pdf",
                )
            }
            PdfAction::Duplicate { ranges, after } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to duplicate pages.".to_owned());
                }
                (
                    "pdf.duplicate-pdf-pages",
                    selection,
                    Operation::Duplicate(parse_ranges(&ranges)?, after),
                    "duplicated.pdf",
                )
            }
            PdfAction::Insert {
                order,
                ranges,
                after,
            } => {
                if selection.len() != 2 {
                    return Err("Select a base PDF and a source PDF.".to_owned());
                }
                let ranges = ranges.as_deref().map(parse_ranges).transpose()?;
                (
                    "pdf.insert-pdf-pages",
                    order_inputs(&selection, &order)?,
                    Operation::Insert(ranges, after),
                    "inserted.pdf",
                )
            }
            PdfAction::InsertBlank {
                page,
                before,
                width_points,
                height_points,
                count,
            } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to insert blank pages.".to_owned());
                }
                let blank = BlankPages {
                    width_points,
                    height_points,
                    count,
                };
                let placement = if before {
                    PagePlacement::Before(page)
                } else {
                    PagePlacement::After(page)
                };
                (
                    "pdf.insert-blank-pages",
                    selection,
                    Operation::InsertBlank(blank, placement),
                    "blank-pages-inserted.pdf",
                )
            }
            PdfAction::Reverse { range } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to reverse pages.".to_owned());
                }
                let range = range
                    .as_deref()
                    .map(|text| {
                        let ranges = parse_ranges(text)?;
                        let [range] = ranges.as_slice() else {
                            return Err("Enter one contiguous page range to reverse.".to_owned());
                        };
                        Ok(range.clone())
                    })
                    .transpose()?;
                (
                    "pdf.reverse-pdf-pages",
                    selection,
                    Operation::Reverse(range),
                    "reversed.pdf",
                )
            }
            PdfAction::Rotate { degrees, ranges } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to rotate pages.".to_owned());
                }
                let rotation = match degrees {
                    90 => ClockwiseRotation::Quarter,
                    180 => ClockwiseRotation::Half,
                    270 => ClockwiseRotation::ThreeQuarters,
                    _ => return Err("Choose 90, 180, or 270 degrees.".to_owned()),
                };
                let ranges = ranges.as_deref().map(parse_ranges).transpose()?;
                (
                    "pdf.rotate-pdf-pages",
                    selection,
                    Operation::Rotate(rotation, ranges),
                    "rotated.pdf",
                )
            }
            PdfAction::Crop {
                left,
                top,
                right,
                bottom,
                ranges,
            } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to crop pages.".to_owned());
                }
                let margins = CropMargins {
                    left,
                    top,
                    right,
                    bottom,
                };
                let ranges = ranges.as_deref().map(parse_ranges).transpose()?;
                (
                    "pdf.crop",
                    selection,
                    Operation::Crop(margins, ranges),
                    "cropped.pdf",
                )
            }
            PdfAction::Resize {
                width_points,
                height_points,
                ranges,
            } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to resize pages.".to_owned());
                }
                let ranges = ranges.as_deref().map(parse_ranges).transpose()?;
                (
                    "pdf.resize-pdf-pages",
                    selection,
                    Operation::Resize(width_points, height_points, ranges),
                    "resized.pdf",
                )
            }
            PdfAction::SplitEvery { pages } => (
                "pdf.split",
                selection,
                Operation::SplitEvery(pages),
                "split",
            ),
            PdfAction::SplitRanges { ranges } => (
                "pdf.split",
                selection,
                Operation::SplitRanges(parse_ranges(&ranges)?),
                "split",
            ),
            PdfAction::Optimize {
                fast_web_view,
                remove_metadata,
            } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to optimize.".to_owned());
                }
                (
                    "pdf.optimize",
                    selection,
                    Operation::Optimize(OptimizeOptions {
                        fast_web_view,
                        remove_metadata,
                    }),
                    "optimized.pdf",
                )
            }
            PdfAction::TargetCompression {
                target_bytes,
                minimum_jpeg_quality,
            } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to compress to a target size.".to_owned());
                }
                let target = CompressionTarget {
                    bytes: target_bytes,
                    minimum_jpeg_quality,
                };
                (
                    "pdf.target-size-pdf-compression",
                    selection,
                    Operation::TargetCompression(target),
                    "target-size.pdf",
                )
            }
            PdfAction::Compress { mode } => {
                if selection.len() != 1 {
                    return Err("Select one PDF to compress.".to_owned());
                }
                (
                    "pdf.compress",
                    selection,
                    Operation::Compress(mode.into()),
                    "compressed.pdf",
                )
            }
        };
        let engine = configured_qpdf()?;
        let dialog = app.dialog().file();
        let folder_output = match operation {
            Operation::Batch { .. } => Some((output_name, "Choose a folder for the batch results")),
            Operation::SplitEvery(_) | Operation::SplitRanges(_) => {
                Some(("-split", "Choose a folder for the split PDFs"))
            }
            Operation::Raster { .. } | Operation::ExtractImages { .. } => {
                Some((output_name, "Choose a folder for the exported images"))
            }
            _ => None,
        };
        let output = if let Some((suffix, title)) = folder_output {
            let Some(input) = inputs.first() else {
                return Err("Select one source PDF.".to_owned());
            };
            let Some(parent) = dialog
                .set_title(title)
                .set_directory(input.parent().unwrap_or(input))
                .blocking_pick_folder()
            else {
                return Ok(None);
            };
            let mut folder = input
                .file_stem()
                .unwrap_or(input.as_os_str())
                .to_os_string();
            folder.push(suffix);
            parent
                .into_path()
                .map_err(|error| error.to_string())?
                .join(folder)
        } else {
            let dialog = if matches!(operation, Operation::ExportText { .. }) {
                dialog.add_filter("Plain text", &["txt"])
            } else {
                dialog.add_filter("PDF", &["pdf"])
            };
            let Some(output) = dialog.set_file_name(output_name).blocking_save_file() else {
                return Ok(None);
            };
            output.into_path().map_err(|error| error.to_string())?
        };
        let tool = tools::find(tool)
            .ok_or_else(|| "PDF operation is missing from the tool registry.".to_owned())?;
        let started = {
            let mut state = jobs.queue.lock().map_err(lock_error)?;
            state
                .0
                .enqueue(JobRequest {
                    tool: tool.id,
                    inputs,
                    output,
                })
                .map_err(|error| format!("Could not queue PDF job: {error:?}"))?;
            let started = state
                .0
                .start_next()
                .ok_or_else(|| "Could not start PDF job.".to_owned())?;
            state.1 = Some(started.id);
            state
                .0
                .update_progress(
                    started.id,
                    Progress {
                        stage: JobStage::Processing,
                        percent: None,
                    },
                )
                .map_err(|error| format!("Could not update PDF job: {error:?}"))?;
            started
        };
        let cancelled = || started.cancellation.is_requested();
        let encrypted_output = matches!(operation, Operation::Protect(_));
        let result = match operation {
            Operation::RemoveWatermark => engine
                .remove_watermarks(
                    &started.request.inputs[0],
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::Batch { effect, program } => {
                let effect = match &effect {
                    BatchRequest::Compress => BatchOperation::Compress,
                    BatchRequest::Watermark { text } => BatchOperation::Watermark {
                        text,
                        browser: program.as_deref().expect("watermark browser resolved"),
                    },
                    BatchRequest::ExportPng { dpi } => BatchOperation::ExportPng {
                        dpi: *dpi,
                        renderer: program.as_deref().expect("PNG renderer resolved"),
                    },
                };
                engine
                    .batch_with_progress(
                        &started.request.inputs,
                        effect,
                        &started.request.output,
                        cancelled,
                        |completed, current| {
                            let file = current
                                .and_then(|path| path.file_name())
                                .map(|name| name.to_string_lossy().into_owned());
                            let _ = app.emit_to(
                                "main",
                                "pdf-batch-progress",
                                BatchProgress {
                                    completed,
                                    total: started.request.inputs.len(),
                                    file,
                                },
                            );
                        },
                    )
                    .map(|result| ResultSummary::Files {
                        path: result.directory.to_string_lossy().into_owned(),
                        files: result.files,
                        output_bytes: result.output_bytes,
                    })
            }
            Operation::Redact(areas, renderer) => engine
                .redact(
                    &started.request.inputs[0],
                    &areas,
                    &renderer,
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),

            Operation::FillSign { edits, signature } => {
                let edits: Vec<_> = edits
                    .into_iter()
                    .map(|edit| FormEdit {
                        id: edit.id,
                        value: match edit.value {
                            FormValueRequest::Text(value) => FormValue::Text(value),
                            FormValueRequest::Checked(value) => FormValue::Checked(value),
                        },
                    })
                    .collect();
                let signature =
                    signature
                        .as_ref()
                        .map(|(position, bytes, width_fraction, browser)| FormSignature {
                            position: *position,
                            image: ImageOverlay {
                                bytes,
                                width_fraction: *width_fraction,
                            },
                            browser,
                        });
                engine
                    .fill_and_sign(
                        &started.request.inputs[0],
                        &edits,
                        signature,
                        &started.request.output,
                        cancelled,
                    )
                    .map(|pdf| ResultSummary::saved(pdf, None))
            }

            Operation::Ocr {
                ranges,
                dpi,
                language,
                renderer,
                extractor,
                tesseract,
            } => engine
                .searchable_pdf(
                    &started.request.inputs[0],
                    OcrOptions {
                        ranges: ranges.as_deref(),
                        dpi,
                        language,
                    },
                    OcrEngines {
                        renderer: &renderer,
                        extractor: &extractor,
                        tesseract: &tesseract,
                    },
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),

            Operation::EditMetadata(changes, remove_xmp) => {
                let changes: Vec<_> = changes
                    .iter()
                    .map(|change| MetadataChange {
                        field: change.field.into(),
                        value: change.value.as_deref(),
                    })
                    .collect();
                engine
                    .edit_metadata(
                        &started.request.inputs[0],
                        &changes,
                        remove_xmp,
                        &started.request.output,
                        cancelled,
                    )
                    .map(|pdf| ResultSummary::saved(pdf, None))
            }

            Operation::Unlock(password) => engine
                .unlock(
                    &started.request.inputs[0],
                    &password,
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),

            Operation::Protect(settings) => engine
                .protect(
                    &started.request.inputs[0],
                    PdfProtection {
                        open_password: &settings.open_password,
                        owner_password: &settings.owner_password,
                        printing: settings.printing.into(),
                        allow_copy: settings.allow_copy,
                        allow_changes: settings.allow_changes,
                    },
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::Protected {
                    path: pdf.path.to_string_lossy().into_owned(),
                    pages: pdf.pages,
                    output_bytes: pdf.output_bytes,
                }),

            Operation::Finish {
                ranges,
                effect,
                browser,
            } => {
                let image = match &effect {
                    FinishRequest::ImageWatermark { base64, .. } => {
                        if base64.len() > MAX_OVERLAY_IMAGE_BYTES.div_ceil(3) * 4 {
                            Err(PdfError::InvalidInput("Choose an image up to 8 MiB"))
                        } else {
                            STANDARD.decode(base64).map_err(|_| {
                                PdfError::InvalidInput("The watermark image could not be read")
                            })
                        }
                    }
                    _ => Ok(Vec::new()),
                };
                image
                    .and_then(|bytes| {
                        let finishing = match effect {
                            FinishRequest::HeaderFooter {
                                ref header,
                                ref footer,
                                header_align,
                                footer_align,
                                margin_points,
                                font,
                                size_points,
                            } => PageFinishing::HeaderFooter {
                                header,
                                footer,
                                header_align: header_align.into(),
                                footer_align: footer_align.into(),
                                margin_points,
                                style: PageTextStyle {
                                    font: font.into(),
                                    size_points,
                                    color: [17, 24, 39],
                                },
                            },
                            FinishRequest::PageNumbers {
                                start,
                                format,
                                ref prefix,
                                ref suffix,
                                font,
                                size_points,
                                alignment,
                                top,
                                margin_points,
                            } => PageFinishing::PageNumbers {
                                start,
                                format: format.into(),
                                prefix,
                                suffix,
                                style: PageTextStyle {
                                    font: font.into(),
                                    size_points,
                                    color: [17, 24, 39],
                                },
                                edge: PageEdge {
                                    alignment: alignment.into(),
                                    top,
                                    margin_points,
                                },
                            },
                            FinishRequest::TextWatermark {
                                ref text,
                                font,
                                size_points,
                                color,
                                placement,
                            } => PageFinishing::TextWatermark {
                                text: TextOverlay {
                                    text,
                                    font: font.into(),
                                    size_points,
                                    color,
                                },
                                placement: placement.into(),
                            },
                            FinishRequest::ImageWatermark {
                                width_fraction,
                                placement,
                                ..
                            } => PageFinishing::ImageWatermark {
                                image: ImageOverlay {
                                    bytes: &bytes,
                                    width_fraction,
                                },
                                placement: placement.into(),
                            },
                        };
                        engine.finish_pages(
                            &started.request.inputs[0],
                            ranges.as_deref(),
                            finishing,
                            &browser,
                            &started.request.output,
                            cancelled,
                        )
                    })
                    .map(|pdf| ResultSummary::saved(pdf, None))
            }
            Operation::Office { converter } => engine
                .office_to_pdf(
                    &started.request.inputs[0],
                    &converter,
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),

            Operation::ExtractImages { extractor } => engine
                .extract_images(
                    &started.request.inputs[0],
                    &extractor,
                    &started.request.output,
                    cancelled,
                )
                .map(|result| ResultSummary::Files {
                    path: result.directory.to_string_lossy().into_owned(),
                    files: result.files,
                    output_bytes: result.output_bytes,
                }),

            Operation::ExportText {
                page_breaks,
                extractor,
            } => engine
                .export_text(
                    &started.request.inputs[0],
                    page_breaks,
                    &extractor,
                    &started.request.output,
                    cancelled,
                )
                .map(|result| ResultSummary::Text {
                    path: result.path.to_string_lossy().into_owned(),
                    output_bytes: result.output_bytes,
                }),

            Operation::Raster {
                ranges,
                dpi,
                format,
                renderer,
            } => engine
                .render_pages(
                    &started.request.inputs[0],
                    RasterExport {
                        ranges: ranges.as_deref(),
                        dpi,
                        format,
                    },
                    &renderer,
                    &started.request.output,
                    cancelled,
                )
                .map(|result| ResultSummary::Files {
                    path: result.directory.to_string_lossy().into_owned(),
                    files: result.files,
                    output_bytes: result.output_bytes,
                }),

            Operation::AddImage {
                position,
                bytes,
                width_fraction,
                browser,
            } => engine
                .add_image(
                    &started.request.inputs[0],
                    position,
                    ImageOverlay {
                        bytes: &bytes,
                        width_fraction,
                    },
                    &browser,
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),

            Operation::AddText {
                position,
                text,
                font,
                size_points,
                color,
                browser,
            } => engine
                .add_text(
                    &started.request.inputs[0],
                    position,
                    TextOverlay {
                        text: &text,
                        font,
                        size_points,
                        color,
                    },
                    &browser,
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),

            Operation::Document {
                paper,
                browser,
                mermaid,
            } => engine
                .document_to_pdf(
                    &started.request.inputs[0],
                    paper,
                    DocumentRenderer {
                        executable: &browser,
                        mermaid: mermaid.as_deref(),
                    },
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::Images(options) => engine
                .images_to_pdf(
                    &started.request.inputs,
                    options,
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::Merge => engine
                .merge(&started.request.inputs, &started.request.output, cancelled)
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::Extract(ranges) => engine
                .extract_pages(
                    &started.request.inputs[0],
                    &ranges,
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::Remove(ranges) => engine
                .remove_pages(
                    &started.request.inputs[0],
                    &ranges,
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::Reorder(order) => engine
                .reorder_pages(
                    &started.request.inputs[0],
                    &order,
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::Duplicate(ranges, after) => engine
                .duplicate_pages(
                    &started.request.inputs[0],
                    &ranges,
                    after,
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::Insert(ranges, after) => engine
                .insert_pages(
                    &started.request.inputs[0],
                    &started.request.inputs[1],
                    ranges.as_deref(),
                    after,
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::InsertBlank(blank, placement) => engine
                .insert_blank_pages(
                    &started.request.inputs[0],
                    blank,
                    placement,
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::Reverse(range) => engine
                .reverse_pages(
                    &started.request.inputs[0],
                    range.as_ref(),
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::Rotate(rotation, ranges) => engine
                .rotate_pages(
                    &started.request.inputs[0],
                    rotation,
                    ranges.as_deref(),
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::Crop(margins, ranges) => engine
                .crop_pages(
                    &started.request.inputs[0],
                    margins,
                    ranges.as_deref(),
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::Resize(width, height, ranges) => engine
                .resize_pages(
                    &started.request.inputs[0],
                    width,
                    height,
                    ranges.as_deref(),
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::SplitEvery(size) => engine
                .split(
                    &started.request.inputs[0],
                    SplitMode::Every(size),
                    &started.request.output,
                    cancelled,
                )
                .map(|result| ResultSummary::Split {
                    path: result.directory.to_string_lossy().into_owned(),
                    parts: result.parts,
                    output_bytes: result.output_bytes,
                }),
            Operation::SplitRanges(ranges) => engine
                .split(
                    &started.request.inputs[0],
                    SplitMode::Ranges(&ranges),
                    &started.request.output,
                    cancelled,
                )
                .map(|result| ResultSummary::Split {
                    path: result.directory.to_string_lossy().into_owned(),
                    parts: result.parts,
                    output_bytes: result.output_bytes,
                }),
            Operation::Optimize(options) => engine
                .optimize(
                    &started.request.inputs[0],
                    options,
                    &started.request.output,
                    cancelled,
                )
                .map(|pdf| ResultSummary::saved(pdf, None)),
            Operation::Compress(mode) => engine
                .compress(
                    &started.request.inputs[0],
                    mode,
                    &started.request.output,
                    cancelled,
                )
                .map(|result| ResultSummary::compression(result, None)),
            Operation::TargetCompression(target) => engine
                .compress_to_target(
                    &started.request.inputs[0],
                    target,
                    &started.request.output,
                    cancelled,
                )
                .map(|result| ResultSummary::compression(result, Some(target.bytes.get()))),
        };
        let outcome = match &result {
            Ok(_) => JobOutcome::Succeeded,
            Err(PdfError::Cancelled) => JobOutcome::Cancelled,
            Err(_) => JobOutcome::Failed,
        };
        let mut state = jobs.queue.lock().map_err(lock_error)?;
        state
            .0
            .finish(started.id, outcome)
            .map_err(|error| format!("Could not finish PDF job: {error:?}"))?;
        state.1 = None;
        if let Ok(summary) = &result {
            let extension = match summary {
                ResultSummary::Saved { .. } | ResultSummary::Protected { .. } => Some("pdf"),
                ResultSummary::Text { .. } => Some("txt"),
                _ => None,
            };
            if !matches!(summary, ResultSummary::NoSavings { .. }) {
                *jobs.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
                    path: started.request.output.clone(),
                    extension,
                });
            }
        }
        if !encrypted_output && matches!(&result, Ok(ResultSummary::Saved { .. })) {
            *jobs.last_saved_pdf.lock().map_err(lock_error)? = Some(started.request.output);
        }
        result.map(Some).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn cancel_pdf(jobs: State<'_, PdfJobs>) -> Result<bool, String> {
    let mut state = jobs.queue.lock().map_err(lock_error)?;
    let Some(id) = state.1 else {
        return Ok(false);
    };
    state
        .0
        .cancel(id)
        .map_err(|error| format!("Could not cancel PDF job: {error:?}"))?;
    Ok(true)
}

#[tauri::command]
pub fn pdf_is_running(jobs: State<'_, PdfJobs>) -> Result<bool, String> {
    Ok(jobs.queue.lock().map_err(lock_error)?.1.is_some())
}

fn lock_error<T>(_: std::sync::PoisonError<T>) -> String {
    "ByteCraft's PDF job state is unavailable.".to_owned()
}

fn order_inputs(selection: &[PathBuf], order: &[usize]) -> Result<Vec<PathBuf>, String> {
    if selection.len() < 2 {
        return Err("Select at least two PDFs to merge.".to_owned());
    }
    ordered_selection(selection, order)
}

fn ordered_selection(selection: &[PathBuf], order: &[usize]) -> Result<Vec<PathBuf>, String> {
    if selection.is_empty() || order.len() != selection.len() {
        return Err("Choose a valid file order.".to_owned());
    }
    let mut seen = vec![false; selection.len()];
    order
        .iter()
        .map(|&index| {
            let used = seen
                .get_mut(index)
                .ok_or_else(|| "Invalid file order.".to_owned())?;
            if std::mem::replace(used, true) {
                return Err("Invalid file order.".to_owned());
            }
            Ok(selection[index].clone())
        })
        .collect()
}

fn parse_ranges(text: &str) -> Result<Vec<RangeInclusive<u32>>, String> {
    let invalid = || "Enter page numbers and ranges like 1, 3-5.".to_owned();
    text.split(',')
        .map(|part| {
            let part = part.trim();
            let (start, end) = part.split_once('-').unwrap_or((part, part));
            let start: u32 = start.trim().parse().map_err(|_| invalid())?;
            let end: u32 = end.trim().parse().map_err(|_| invalid())?;
            if start == 0 || start > end {
                return Err(invalid());
            }
            Ok(start..=end)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn parses_page_ranges_and_rejects_invalid_selections() {
        assert_eq!(parse_ranges("1, 3-5").unwrap(), [1..=1, 3..=5]);
        for input in ["", "0", "5-3", "1,", "1-2-3", "abc"] {
            assert!(parse_ranges(input).is_err(), "{input}");
        }
    }

    #[test]
    fn permits_only_a_permutation_of_selected_paths() {
        let files = [
            Path::new("first.pdf").into(),
            Path::new("second.pdf").into(),
        ];
        assert_eq!(
            order_inputs(&files, &[1, 0]).unwrap(),
            [files[1].clone(), files[0].clone()]
        );
        assert!(order_inputs(&files, &[0, 0]).is_err());
        assert!(order_inputs(&files, &[0, 2]).is_err());
    }
}
