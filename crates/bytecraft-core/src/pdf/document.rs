pub(crate) mod chromium;

use super::{PdfError, PdfResult, Qpdf, StagedOutput};
use ammonia::Builder;
use base64::{Engine, engine::general_purpose::STANDARD};
use pulldown_cmark::{Options, Parser, html};
use std::{
    borrow::Cow,
    fs::{self, File},
    io::{self, Read},
    path::Path,
    sync::Mutex,
};
use url::Url;

const MAX_SOURCE: u64 = 4 * 1024 * 1024;
const MAX_IMAGE: u64 = 4 * 1024 * 1024;
const MAX_IMAGES: u64 = 16 * 1024 * 1024;
const MAX_PAGES: u32 = 500;

#[derive(Debug, Clone, Copy)]
pub enum DocumentPaper {
    A4,
    Letter,
}

pub struct DocumentRenderer<'a> {
    /// A trusted, locally installed Chromium, Chrome or Edge executable.
    pub executable: &'a Path,
    /// The bundled standalone Mermaid build, supplied by the application.
    pub mermaid: Option<&'a str>,
}

#[derive(Clone, Copy)]
enum SourceFormat {
    Html,
    Markdown,
    Text,
}

impl SourceFormat {
    fn from_path(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "htm" | "html" => Some(Self::Html),
            "md" | "markdown" => Some(Self::Markdown),
            "txt" => Some(Self::Text),
            _ => None,
        }
    }
}

pub fn is_document_path(path: &Path) -> bool {
    SourceFormat::from_path(path).is_some()
}

impl Qpdf {
    pub fn preview_document(
        &self,
        source: &Path,
        paper: DocumentPaper,
        renderer: DocumentRenderer<'_>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, PdfError> {
        let folder = tempfile::Builder::new()
            .prefix("bytecraft-preview-")
            .tempdir()?;
        let preview = folder.path().join("preview.pdf");
        let result = self.document_to_pdf(source, paper, renderer, &preview, &cancelled)?;
        if cancelled() {
            return Err(PdfError::Cancelled);
        }
        if result.output_bytes > 32 * 1024 * 1024 {
            return Err(PdfError::InvalidOutput(
                "Layout preview supports PDFs up to 32 MiB",
            ));
        }
        Ok(bounded_file(&result.path, 32 * 1024 * 1024)?)
    }

    pub fn document_to_pdf(
        &self,
        source: &Path,
        paper: DocumentPaper,
        renderer: DocumentRenderer<'_>,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let operation = self.operation(&cancelled)?;
        operation.check_active()?;
        let format = SourceFormat::from_path(source).ok_or(PdfError::InvalidInput(
            "Choose an HTML, Markdown, or TXT file",
        ))?;
        let source = source.canonicalize()?;
        let bytes = bounded_file(&source, MAX_SOURCE).map_err(|error| {
            if error.kind() == io::ErrorKind::FileTooLarge {
                PdfError::InvalidInput("Document input exceeds 4 MiB")
            } else {
                io::Error::new(
                    error.kind(),
                    format!("Could not read the source document: {error}"),
                )
                .into()
            }
        })?;
        let text = std::str::from_utf8(&bytes)
            .ok()
            .filter(|text| !text.contains('\0'))
            .ok_or(PdfError::InvalidInput("The source must be UTF-8 text"))?
            .trim_start_matches('\u{feff}');
        let body = match format {
            SourceFormat::Html => text.to_owned(),
            SourceFormat::Markdown => {
                let mut body = String::new();
                let options = Options::ENABLE_TABLES
                    | Options::ENABLE_STRIKETHROUGH
                    | Options::ENABLE_TASKLISTS
                    | Options::ENABLE_FOOTNOTES;
                html::push_html(&mut body, Parser::new_ext(text, options));
                body
            }
            SourceFormat::Text => format!(
                "<pre class=\"bc-text\">{}</pre>",
                text.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
            ),
        };
        let body = sanitize(&body, source.parent().expect("canonical file has parent"));
        let mermaid = renderer
            .mermaid
            .filter(|_| body.contains("language-mermaid"));
        let html = format!(
            r#"<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; object-src 'none'"></head><body><main id="bc-document">{body}</main></body></html>"#
        );
        let (width, height) = match paper {
            DocumentPaper::A4 => (793.7, 1122.52),
            DocumentPaper::Letter => (816., 1056.),
        };
        let portrait_markdown = matches!(format, SourceFormat::Markdown);
        let layout = format!(
            "{}({width},{height},{portrait_markdown})",
            include_str!("document/layout.js")
        );
        let output = StagedOutput::new(destination)?;
        let profile = tempfile::Builder::new()
            .prefix("bytecraft-browser-")
            .tempdir()?;
        chromium::render(
            &operation,
            renderer.executable,
            profile.path(),
            &html,
            &layout,
            mermaid,
            output.path(),
        )?;
        let pages = operation.count_pages(output.path())?;
        if !(1..=MAX_PAGES).contains(&pages) {
            return Err(PdfError::InvalidOutput(
                "Document exports support up to 500 PDF pages",
            ));
        }
        operation.publish(output, pages)
    }
}

fn bounded_file(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a regular file",
        ));
    }
    if metadata.len() > limit {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(bytes)
}

fn sanitize(html: &str, directory: &Path) -> String {
    let base = Url::from_directory_path(directory).ok();
    let directory = directory.to_owned();
    let remaining = Mutex::new(MAX_IMAGES);
    let mut builder = Builder::default();
    builder
        .clean_content_tags(
            [
                "script",
                "iframe",
                "object",
                "template",
                "noscript",
                "foreignObject",
            ]
            .into_iter()
            .collect(),
        )
        .add_tags([
            "style",
            "main",
            "article",
            "figure",
            "figcaption",
            "caption",
            "colgroup",
            "col",
            "svg",
            "g",
            "path",
            "rect",
            "circle",
            "ellipse",
            "line",
            "polyline",
            "polygon",
            "text",
            "tspan",
            "defs",
            "title",
            "desc",
            "linearGradient",
            "radialGradient",
            "stop",
            "clipPath",
            "marker",
        ])
        .add_url_schemes(["data"])
        .add_generic_attributes(["style", "id", "class", "lang", "dir", "role", "aria-label"])
        .add_tag_attributes("img", ["alt", "width", "height"])
        .add_tag_attributes(
            "svg",
            ["viewBox", "width", "height", "preserveAspectRatio", "xmlns"],
        )
        .add_tag_attributes("col", ["span"])
        .add_tag_attributes("th", ["rowspan", "colspan", "scope"])
        .add_tag_attributes("td", ["rowspan", "colspan"]);
    for tag in [
        "svg",
        "g",
        "path",
        "rect",
        "circle",
        "ellipse",
        "line",
        "polyline",
        "polygon",
        "text",
        "tspan",
        "linearGradient",
        "radialGradient",
        "stop",
        "clipPath",
        "marker",
    ] {
        builder.add_tag_attributes(
            tag,
            [
                "d",
                "x",
                "y",
                "cx",
                "cy",
                "r",
                "rx",
                "ry",
                "x1",
                "x2",
                "y1",
                "y2",
                "points",
                "width",
                "height",
                "fill",
                "stroke",
                "stroke-width",
                "stroke-dasharray",
                "opacity",
                "transform",
                "font-size",
                "font-family",
                "text-anchor",
                "offset",
                "stop-color",
                "stop-opacity",
                "clip-path",
                "marker-start",
                "marker-end",
                "viewBox",
                "refX",
                "refY",
                "markerWidth",
                "markerHeight",
                "orient",
                "gradientUnits",
                "gradientTransform",
            ],
        );
    }
    builder.attribute_filter(move |tag, attr, value| {
        if tag == "img" && attr == "src" {
            let mut budget = remaining.lock().ok()?;
            if let Some(data) = value.strip_prefix("data:") {
                return embedded_image(data, &mut budget).map(Cow::Owned);
            }
            return local_image(&directory, base.as_ref()?, value, &mut budget).map(Cow::Owned);
        }
        if attr == "id" && (value == "bc-document" || value.starts_with("bc-mermaid-")) {
            return None;
        }
        if attr == "href"
            && Url::parse(value)
                .is_ok_and(|url| !matches!(url.scheme(), "http" | "https" | "mailto" | "tel"))
        {
            return None;
        }
        Some(Cow::Borrowed(value))
    });
    builder.clean(html).to_string()
}

fn local_image(directory: &Path, base: &Url, value: &str, budget: &mut u64) -> Option<String> {
    if value.is_empty() || value.starts_with(['/', '\\']) || value.contains([':', '\\']) {
        return None;
    }
    let url = base.join(value).ok()?;
    let file = url.to_file_path().ok()?.canonicalize().ok()?;
    if !file.starts_with(directory) {
        return None;
    }
    let media_type = match file.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => return None,
    };
    let bytes = bounded_file(&file, MAX_IMAGE.min(*budget)).ok()?;
    *budget -= bytes.len() as u64;
    Some(format!(
        "data:{media_type};base64,{}",
        STANDARD.encode(bytes)
    ))
}

fn embedded_image(data: &str, budget: &mut u64) -> Option<String> {
    let (header, encoded) = data.split_once(',')?;
    let mime = header.strip_suffix(";base64")?;
    if !matches!(
        mime,
        "image/png" | "image/jpeg" | "image/webp" | "image/gif" | "image/svg+xml"
    ) {
        return None;
    }
    let limit = MAX_IMAGE.min(*budget);
    if encoded.len() as u64 > limit.div_ceil(3) * 4 {
        return None;
    }
    let bytes = STANDARD.decode(encoded).ok()?;
    if bytes.len() as u64 > limit {
        return None;
    }
    *budget -= bytes.len() as u64;
    Some(format!("data:{mime};base64,{encoded}"))
}
