use super::{
    CompressionMode, CompressionResult, ExportedFiles, MAX_CONVERSION_INPUT, OverlayFont,
    PageFinishing, PdfError, Qpdf, RasterExport, RasterFormat, StagedDirectory, TextOverlay,
    WatermarkPlacement,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_FILES: usize = 32;
const MAX_PAGES: u32 = 200;
const MAX_OUTPUT: u64 = 512 * 1024 * 1024;

pub enum BatchOperation<'a> {
    Compress,
    Watermark { text: &'a str, browser: &'a Path },
    ExportPng { dpi: u16, renderer: &'a Path },
}

impl Qpdf {
    pub fn batch(
        &self,
        inputs: &[PathBuf],
        effect: BatchOperation<'_>,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<ExportedFiles, PdfError> {
        self.batch_with_progress(inputs, effect, destination, cancelled, |_, _| {})
    }

    /// Report the completed input count and the next file before it is processed.
    /// A missing next file means the validated batch is ready for publication.
    pub fn batch_with_progress(
        &self,
        inputs: &[PathBuf],
        effect: BatchOperation<'_>,
        destination: &Path,
        cancelled: impl Fn() -> bool,
        mut progress: impl FnMut(usize, Option<&Path>),
    ) -> Result<ExportedFiles, PdfError> {
        if !(2..=MAX_FILES).contains(&inputs.len()) {
            return Err(PdfError::InvalidInput("Choose 2 to 32 PDFs"));
        }
        let operation = self.operation(&cancelled)?;
        let output = StagedDirectory::new(destination)?;
        let interrupted = || operation.check_active().is_err();
        let mut remaining = MAX_CONVERSION_INPUT;
        let mut pages = 0_u32;
        let mut files = 0;
        let mut output_bytes = 0;
        for (index, input) in inputs.iter().enumerate() {
            operation.check_active()?;
            progress(index, Some(input));
            let number = index + 1;
            let result = (|| {
                let (source, size) = operation.snapshot_with_limit(
                    input,
                    &output.path().join("input.pdf"),
                    remaining,
                )?;
                remaining -= size;
                pages = pages.saturating_add(operation.inspect_input(&source, 1)?.1);
                if pages > MAX_PAGES {
                    return Err(PdfError::InvalidInput(
                        "Choose PDFs with up to 200 pages in total",
                    ));
                }
                let stem: String = input
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .unwrap_or("document")
                    .chars()
                    .take(48)
                    .collect();
                let folder = output.path().join(format!("{number:02}-{stem}-output"));
                let result = match effect {
                    BatchOperation::Compress => {
                        fs::create_dir(&folder)?;
                        let target = folder.join("compressed.pdf");
                        let bytes = match self.compress(
                            &source,
                            CompressionMode::Lossless,
                            &target,
                            interrupted,
                        )? {
                            CompressionResult::Compressed { output_bytes, .. } => output_bytes,
                            CompressionResult::NoSavings { .. } => {
                                operation.check_active()?;
                                source.persist(&target).map_err(|error| error.error)?;
                                size
                            }
                        };
                        (1, bytes)
                    }
                    BatchOperation::Watermark { text, browser } => {
                        fs::create_dir(&folder)?;
                        let pdf = self.finish_pages(
                            &source,
                            None,
                            PageFinishing::TextWatermark {
                                text: TextOverlay {
                                    text,
                                    font: OverlayFont::Sans,
                                    size_points: 36.0,
                                    color: [72, 72, 72],
                                },
                                placement: WatermarkPlacement {
                                    x: 0.5,
                                    y: 0.5,
                                    degrees: -35.0,
                                    opacity: 0.3,
                                },
                            },
                            browser,
                            &folder.join("watermarked.pdf"),
                            interrupted,
                        )?;
                        (1, pdf.output_bytes)
                    }
                    BatchOperation::ExportPng { dpi, renderer } => {
                        let export = self.render_pages(
                            &source,
                            RasterExport {
                                ranges: None,
                                dpi,
                                format: RasterFormat::Png { transparent: false },
                            },
                            renderer,
                            &folder,
                            interrupted,
                        )?;
                        (export.files, export.output_bytes)
                    }
                };
                Ok(result)
            })();
            operation.check_active()?;
            let (count, bytes) = result.map_err(|source| PdfError::InputFailed {
                input: number,
                source: Box::new(source),
            })?;
            files += count;
            output_bytes += bytes;
            if output_bytes > MAX_OUTPUT {
                return Err(PdfError::InvalidOutput("Batch output exceeds 512 MiB"));
            }
        }
        operation.check_active()?;
        progress(inputs.len(), None);
        operation.check_active()?;
        Ok(ExportedFiles {
            directory: output.publish()?,
            files,
            output_bytes,
        })
    }
}
