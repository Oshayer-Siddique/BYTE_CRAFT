use crate::format::FileFormat;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Pdf,
    Image,
    Video,
    Audio,
    Document,
    Archive,
    Data,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// This tool accepts regular files regardless of recognized format.
    AnyFile,
    /// These are initial signature matches. The engine still validates the input.
    Signatures(&'static [FileFormat]),
    /// The current signature detector cannot establish compatibility.
    RequiresProbe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolId(&'static str);

impl ToolId {
    pub fn as_str(self) -> &'static str {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tool {
    pub id: ToolId,
    pub name: &'static str,
    pub category: Category,
    pub input: Input,
}

impl Tool {
    const fn new(id: &'static str, name: &'static str, category: Category, input: Input) -> Self {
        Self {
            id: ToolId(id),
            name,
            category,
            input,
        }
    }

    /// Report a signature-level match for one regular file.
    pub fn matches_format(self, format: Option<FileFormat>) -> bool {
        match self.input {
            Input::AnyFile => true,
            Input::Signatures(formats) => format.is_some_and(|found| formats.contains(&found)),
            Input::RequiresProbe => false,
        }
    }
}

const PDF: Input = Input::Signatures(&[FileFormat::Pdf]);
const RASTER_IMAGES: Input = Input::Signatures(&[
    FileFormat::Png,
    FileFormat::Jpeg,
    FileFormat::Gif,
    FileFormat::WebP,
]);
const AUDIO: Input = Input::Signatures(&[FileFormat::Wave, FileFormat::Flac]);

/// The frozen v0.1 catalog in user-facing order.
pub const CATALOG: &[Tool] = &[
    Tool::new("pdf.merge", "Merge PDF", Category::Pdf, PDF),
    Tool::new("pdf.split", "Split PDF", Category::Pdf, PDF),
    Tool::new(
        "pdf.extract-pdf-pages",
        "Extract PDF Pages",
        Category::Pdf,
        PDF,
    ),
    Tool::new(
        "pdf.remove-pdf-pages",
        "Remove PDF Pages",
        Category::Pdf,
        PDF,
    ),
    Tool::new(
        "pdf.reorder-pdf-pages",
        "Reorder PDF Pages",
        Category::Pdf,
        PDF,
    ),
    Tool::new(
        "pdf.rotate-pdf-pages",
        "Rotate PDF Pages",
        Category::Pdf,
        PDF,
    ),
    Tool::new(
        "pdf.duplicate-pdf-pages",
        "Duplicate PDF Pages",
        Category::Pdf,
        PDF,
    ),
    Tool::new(
        "pdf.insert-pdf-pages",
        "Insert PDF Pages",
        Category::Pdf,
        PDF,
    ),
    Tool::new(
        "pdf.insert-blank-pages",
        "Insert Blank Pages",
        Category::Pdf,
        PDF,
    ),
    Tool::new(
        "pdf.reverse-pdf-pages",
        "Reverse PDF Pages",
        Category::Pdf,
        PDF,
    ),
    Tool::new("pdf.crop", "Crop PDF", Category::Pdf, PDF),
    Tool::new(
        "pdf.resize-pdf-pages",
        "Resize PDF Pages",
        Category::Pdf,
        PDF,
    ),
    Tool::new("pdf.compress", "Compress PDF", Category::Pdf, PDF),
    Tool::new(
        "pdf.target-size-pdf-compression",
        "Target-Size PDF Compression",
        Category::Pdf,
        PDF,
    ),
    Tool::new("pdf.optimize", "Optimize PDF", Category::Pdf, PDF),
    Tool::new(
        "pdf.images",
        "Images → PDF",
        Category::Pdf,
        Input::Signatures(crate::format::PDF_IMAGE_FORMATS),
    ),
    Tool::new("pdf.jpg", "PDF → JPG", Category::Pdf, PDF),
    Tool::new("pdf.png", "PDF → PNG", Category::Pdf, PDF),
    Tool::new("pdf.webp", "PDF → WebP", Category::Pdf, PDF),
    Tool::new("pdf.text", "PDF → Text", Category::Pdf, PDF),
    Tool::new(
        "pdf.office",
        "Office → PDF",
        Category::Pdf,
        Input::RequiresProbe,
    ),
    Tool::new(
        "pdf.html-markdown-txt",
        "HTML / Markdown / TXT → PDF",
        Category::Pdf,
        Input::RequiresProbe,
    ),
    Tool::new(
        "pdf.add-text-watermark",
        "Add Text Watermark",
        Category::Pdf,
        PDF,
    ),
    Tool::new(
        "pdf.add-image-watermark",
        "Add Image Watermark",
        Category::Pdf,
        PDF,
    ),
    Tool::new(
        "pdf.add-page-numbers",
        "Add Page Numbers",
        Category::Pdf,
        PDF,
    ),
    Tool::new("pdf.header-footer", "Header & Footer", Category::Pdf, PDF),
    Tool::new("pdf.add-text-to", "Add Text to PDF", Category::Pdf, PDF),
    Tool::new("pdf.add-image-to", "Add Image to PDF", Category::Pdf, PDF),
    Tool::new("pdf.protect", "Protect PDF", Category::Pdf, PDF),
    Tool::new("pdf.unlock", "Unlock PDF", Category::Pdf, PDF),
    Tool::new(
        "pdf.metadata-manager",
        "PDF Metadata Manager",
        Category::Pdf,
        PDF,
    ),
    Tool::new(
        "pdf.extract-pdf-images",
        "Extract PDF Images",
        Category::Pdf,
        PDF,
    ),
    Tool::new(
        "image.universal-image-converter",
        "Universal Image Converter",
        Category::Image,
        RASTER_IMAGES,
    ),
    Tool::new(
        "image.compressor",
        "Image Compressor",
        Category::Image,
        RASTER_IMAGES,
    ),
    Tool::new(
        "image.target-size-image-compression",
        "Target-Size Image Compression",
        Category::Image,
        RASTER_IMAGES,
    ),
    Tool::new(
        "image.resize",
        "Resize Image",
        Category::Image,
        RASTER_IMAGES,
    ),
    Tool::new("image.crop", "Crop Image", Category::Image, RASTER_IMAGES),
    Tool::new(
        "image.rotate-flip",
        "Rotate & Flip Image",
        Category::Image,
        RASTER_IMAGES,
    ),
    Tool::new(
        "image.watermark",
        "Image Watermark",
        Category::Image,
        RASTER_IMAGES,
    ),
    Tool::new(
        "image.metadata-cleaner",
        "Image Metadata Cleaner",
        Category::Image,
        RASTER_IMAGES,
    ),
    Tool::new(
        "image.svg-converter",
        "SVG Converter",
        Category::Image,
        Input::RequiresProbe,
    ),
    Tool::new(
        "image.gif-tools",
        "GIF Tools",
        Category::Image,
        RASTER_IMAGES,
    ),
    Tool::new(
        "video.universal-video-converter",
        "Universal Video Converter",
        Category::Video,
        Input::RequiresProbe,
    ),
    Tool::new(
        "video.compressor",
        "Video Compressor",
        Category::Video,
        Input::RequiresProbe,
    ),
    Tool::new(
        "video.target-size-video-compression",
        "Target-Size Video Compression",
        Category::Video,
        Input::RequiresProbe,
    ),
    Tool::new(
        "video.trim",
        "Trim Video",
        Category::Video,
        Input::RequiresProbe,
    ),
    Tool::new(
        "video.merge-videos",
        "Merge Videos",
        Category::Video,
        Input::RequiresProbe,
    ),
    Tool::new(
        "video.extract-audio-from",
        "Extract Audio from Video",
        Category::Video,
        Input::RequiresProbe,
    ),
    Tool::new(
        "video.gif",
        "Video → GIF",
        Category::Video,
        Input::RequiresProbe,
    ),
    Tool::new(
        "video.frame-thumbnail-extractor",
        "Video Frame / Thumbnail Extractor",
        Category::Video,
        Input::RequiresProbe,
    ),
    Tool::new(
        "audio.universal-audio-converter",
        "Universal Audio Converter",
        Category::Audio,
        AUDIO,
    ),
    Tool::new(
        "audio.compressor",
        "Audio Compressor",
        Category::Audio,
        AUDIO,
    ),
    Tool::new("audio.trim", "Trim Audio", Category::Audio, AUDIO),
    Tool::new("audio.merge", "Merge Audio", Category::Audio, AUDIO),
    Tool::new(
        "audio.normalize-volume",
        "Normalize Volume",
        Category::Audio,
        AUDIO,
    ),
    Tool::new(
        "audio.speed-changer",
        "Audio Speed Changer",
        Category::Audio,
        AUDIO,
    ),
    Tool::new(
        "audio.metadata-editor",
        "Audio Metadata Editor",
        Category::Audio,
        AUDIO,
    ),
    Tool::new(
        "document.word-document-converter",
        "Word Document Converter",
        Category::Document,
        Input::RequiresProbe,
    ),
    Tool::new(
        "document.spreadsheet-converter",
        "Spreadsheet Converter",
        Category::Document,
        Input::RequiresProbe,
    ),
    Tool::new(
        "document.presentation-converter",
        "Presentation Converter",
        Category::Document,
        Input::RequiresProbe,
    ),
    Tool::new(
        "document.markdown-converter",
        "Markdown Converter",
        Category::Document,
        Input::RequiresProbe,
    ),
    Tool::new(
        "document.html-text-converter",
        "HTML / Text Converter",
        Category::Document,
        Input::RequiresProbe,
    ),
    Tool::new(
        "archive.create",
        "Create Archive",
        Category::Archive,
        Input::AnyFile,
    ),
    Tool::new(
        "archive.extract",
        "Extract Archive",
        Category::Archive,
        Input::RequiresProbe,
    ),
    Tool::new(
        "archive.converter",
        "Archive Converter",
        Category::Archive,
        Input::RequiresProbe,
    ),
    Tool::new(
        "archive.password-protected",
        "Password-Protected Archive",
        Category::Archive,
        Input::AnyFile,
    ),
    Tool::new(
        "archive.inspector",
        "Archive Inspector",
        Category::Archive,
        Input::RequiresProbe,
    ),
    Tool::new(
        "data.structured-data-converter",
        "Structured Data Converter",
        Category::Data,
        Input::RequiresProbe,
    ),
    Tool::new(
        "data.csv-tsv-json-converter",
        "CSV / TSV / JSON Converter",
        Category::Data,
        Input::RequiresProbe,
    ),
    Tool::new(
        "data.file-checksum-tool",
        "File Checksum Tool",
        Category::Data,
        Input::AnyFile,
    ),
];

pub const PDF_EXTENSIONS: &[Tool] = &[
    Tool::new("pdf.ocr", "Searchable PDF (OCR)", Category::Pdf, PDF),
    Tool::new("pdf.fill-sign", "Fill & Sign", Category::Pdf, PDF),
    Tool::new("pdf.redact", "Permanent Redaction", Category::Pdf, PDF),
    Tool::new(
        "pdf.remove-watermark",
        "Remove Watermark",
        Category::Pdf,
        PDF,
    ),
    Tool::new("pdf.batch", "Batch Processing", Category::Pdf, PDF),
    Tool::new("pdf.compare", "Compare PDFs", Category::Pdf, PDF),
];

pub fn find(id: &str) -> Option<&'static Tool> {
    CATALOG
        .iter()
        .chain(PDF_EXTENSIONS)
        .find(|tool| tool.id.as_str() == id)
}

/// A caller supplies IDs whose processing handlers are registered and whose
/// runtime requirements passed capability checks. An empty list exposes no tools.
pub fn available_for(
    format: Option<FileFormat>,
    ready: &[ToolId],
) -> impl Iterator<Item = &'static Tool> + '_ {
    CATALOG
        .iter()
        .chain(PDF_EXTENSIONS)
        .filter(move |tool| ready.contains(&tool.id) && tool.matches_format(format))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_ids_and_names_match_the_project_specification() {
        let catalog = include_str!("../../../docs/tool-catalog.md");
        let documented: Vec<_> = catalog
            .lines()
            .filter_map(|line| {
                let mut cells = line.split('|').skip(1).map(str::trim);
                cells.next()?.parse::<usize>().ok()?;
                let id = cells.next()?.strip_prefix('`')?.strip_suffix('`')?;
                Some((id, cells.next()?))
            })
            .collect();
        let actual: Vec<_> = CATALOG
            .iter()
            .map(|tool| (tool.id.as_str(), tool.name))
            .collect();

        assert_eq!(actual.len(), 70);
        assert_eq!(actual, documented);
        assert_eq!(
            actual
                .iter()
                .map(|(id, _)| id)
                .collect::<HashSet<_>>()
                .len(),
            70
        );
    }

    #[test]
    fn only_ready_tools_that_match_the_input_are_offered() {
        let merge = find("pdf.merge").unwrap().id;
        let resize = find("image.resize").unwrap().id;
        let ready = [merge, resize];

        let result: Vec<_> = available_for(Some(FileFormat::Pdf), &ready)
            .map(|tool| tool.id)
            .collect();
        assert_eq!(result, [merge]);
        assert_eq!(available_for(Some(FileFormat::Pdf), &[]).count(), 0);
        assert_eq!(available_for(None, &ready).count(), 0);
    }

    #[test]
    fn ambiguous_container_requires_probing_before_suggesting_conversion() {
        let office = find("pdf.office").unwrap().id;
        let extract = find("archive.extract").unwrap().id;
        let checksum = find("data.file-checksum-tool").unwrap().id;
        let ready = [office, extract, checksum];

        let result: Vec<_> = available_for(Some(FileFormat::ZipContainer), &ready)
            .map(|tool| tool.id)
            .collect();
        assert_eq!(result, [checksum]);
    }
}
