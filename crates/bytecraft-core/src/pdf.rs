mod batch;
pub use batch::BatchOperation;
mod compression;
mod document;
mod finish;
mod forms;
mod geometry;
mod image_export;
mod images;
mod metadata;
mod ocr;
pub(crate) mod office;
mod optimize;
mod overlay;
mod protection;
mod raster;
mod redaction;
mod text_export;
mod watermark;
pub(crate) use document::chromium::capture_svg;

pub use compression::{CompressionMode, CompressionResult, CompressionTarget};
pub use document::{DocumentPaper, DocumentRenderer, is_document_path};
pub use finish::{
    PageAlignment, PageEdge, PageFinishing, PageNumberFormat, PageTextStyle, WatermarkPlacement,
};
pub use forms::{FormEdit, FormField, FormSignature, FormValue};
pub use geometry::CropMargins;
pub use images::{ImageLayout, ImagePageOptions, MAX_IMAGES_PER_PDF};
pub use metadata::{MetadataChange, MetadataField, PdfMetadata};
pub use ocr::{OcrEngines, OcrLanguage, OcrOptions};
pub use office::{OFFICE_EXTENSIONS, is_office_path};
pub use optimize::OptimizeOptions;
pub use overlay::{
    ImageOverlay, MAX_OVERLAY_IMAGE_BYTES, OverlayFont, OverlayPosition, TextOverlay,
};
pub use protection::{PdfPrinting, PdfProtection};
pub use raster::{ExportedFiles, RasterExport, RasterFormat};
pub use redaction::RedactionArea;
pub use text_export::ExportedText;

use crate::output::{StagedDirectory, StagedOutput};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io::{self, BufWriter, Read, Seek, Write};
use std::num::{NonZeroU16, NonZeroU32};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const CAPTURE_LIMIT: u64 = 4096;
const MAX_CONVERSION_INPUT: u64 = 512 * 1024 * 1024;
const DOCUMENT_INSPECTION_LIMIT: u64 = 8 * 1024 * 1024;

#[derive(Debug)]
pub enum PdfError {
    Io(io::Error),
    InvalidInput(&'static str),
    Encrypted {
        input: usize,
    },
    SignedDocument,
    InspectionLimit,
    InputFailed {
        input: usize,
        source: Box<Self>,
    },
    EngineFailed(ExitStatus),
    ExternalFailed {
        engine: &'static str,
        status: ExitStatus,
    },
    InvalidOutput(&'static str),
    Cancelled,
    Timeout,
}

impl From<io::Error> for PdfError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl fmt::Display for PdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::InvalidInput(message) | Self::InvalidOutput(message) => f.write_str(message),
            Self::Encrypted { input } => write!(f, "input {input} is encrypted"),
            Self::SignedDocument => {
                f.write_str("rewriting this PDF would invalidate its signature")
            }
            Self::InspectionLimit => f.write_str("PDF metadata exceeds the inspection limit"),
            Self::InputFailed { input, source } => write!(f, "input {input}: {source}"),
            Self::EngineFailed(status) => write!(f, "QPDF exited with {status}"),
            Self::ExternalFailed { engine, status } => write!(f, "{engine} exited with {status}"),
            Self::Cancelled => f.write_str("PDF operation cancelled"),
            Self::Timeout => f.write_str("PDF operation timed out"),
        }
    }
}

impl std::error::Error for PdfError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::InputFailed { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct PdfResult {
    pub output_bytes: u64,
    pub path: PathBuf,
    pub pages: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockwiseRotation {
    Quarter = 90,
    Half = 180,
    ThreeQuarters = 270,
}

#[derive(Debug, Clone, Copy)]
pub struct BlankPages {
    pub width_points: f64,
    pub height_points: f64,
    pub count: NonZeroU16,
}

#[derive(Debug, Clone, Copy)]
pub enum PagePlacement {
    Before(NonZeroU32),
    After(NonZeroU32),
}

#[derive(Debug, Clone, Copy)]
pub enum SplitMode<'a> {
    Every(NonZeroU32),
    Ranges(&'a [RangeInclusive<u32>]),
}

#[derive(Debug, PartialEq, Eq)]
pub struct SplitResult {
    pub output_bytes: u64,
    pub directory: PathBuf,
    pub parts: usize,
}

pub struct Qpdf {
    executable: PathBuf,
    timeout: Duration,
}

impl Qpdf {
    pub fn inspect_page_count(
        &self,
        input: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<u32, PdfError> {
        self.operation(&cancelled)?
            .inspect_input(input, 1)
            .map(|(_, pages)| pages)
    }

    /// The application supplies a trusted executable path.
    pub fn new(executable: &Path, timeout: Duration) -> io::Result<Self> {
        let executable = executable.canonicalize()?;
        if !executable.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "QPDF is not a file",
            ));
        }
        Ok(Self {
            executable,
            timeout,
        })
    }

    /// Copy pages in the supplied order. Document-level features such as
    /// bookmarks and signatures are subject to QPDF's page-copy semantics.
    pub fn merge(
        &self,
        inputs: &[PathBuf],
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        if inputs.len() < 2 {
            return Err(PdfError::InvalidInput("merge requires two or more PDFs"));
        }

        let output = StagedOutput::new(destination)?;
        let operation = self.operation(&cancelled)?;
        let mut expected_pages = 0_u32;
        let mut args = vec![OsString::from("--empty"), OsString::from("--pages")];
        for (index, input) in inputs.iter().enumerate() {
            let input_number = index + 1;
            let (path, pages) = operation.inspect_input(input, input_number)?;
            expected_pages = expected_pages
                .checked_add(pages)
                .ok_or(PdfError::InvalidInput("too many pages"))?;
            args.push(qpdf_path(&path)?.to_owned());
            args.push(OsString::from("1-z"));
        }
        args.push(OsString::from("--"));
        args.push(qpdf_path(output.path())?.to_owned());
        operation.expect_success(args.iter().map(OsString::as_os_str))?;
        operation.publish(output, expected_pages)
    }

    /// Extract one or more inclusive, one-based ranges into one PDF in the
    /// supplied order. The source is preserved, including when validation fails.
    pub fn extract_pages(
        &self,
        input: &Path,
        ranges: &[RangeInclusive<u32>],
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        if ranges.is_empty() {
            return Err(PdfError::InvalidInput("select at least one page"));
        }

        let operation = self.operation(&cancelled)?;
        let (input, pages) = operation.inspect_input(input, 1)?;
        let mut expected_pages = 0_u32;
        let mut selection = Vec::with_capacity(ranges.len());
        for range in ranges {
            expected_pages = expected_pages
                .checked_add(range_length(range, pages)?)
                .ok_or(PdfError::InvalidInput("too many selected pages"))?;
            selection.push(format!("{}-{}", range.start(), range.end()));
        }

        let output = StagedOutput::new(destination)?;
        operation.copy_pages(&input, &selection.join(","), output.path())?;
        operation.publish(output, expected_pages)
    }

    /// Write one validated PDF per range into a new result directory.
    pub fn split(
        &self,
        input: &Path,
        mode: SplitMode<'_>,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<SplitResult, PdfError> {
        let operation = self.operation(&cancelled)?;
        let (input, pages) = operation.inspect_input(input, 1)?;
        let (parts, ranges): (usize, Box<dyn Iterator<Item = RangeInclusive<u32>>>) = match mode {
            SplitMode::Every(size) => {
                let size = size.get();
                let ranges = (1..=pages)
                    .step_by(size as usize)
                    .map(move |start| start..=pages.min(start.saturating_add(size - 1)));
                (pages.div_ceil(size) as usize, Box::new(ranges))
            }
            SplitMode::Ranges(ranges) => {
                if ranges.is_empty() {
                    return Err(PdfError::InvalidInput("select at least one page range"));
                }
                for range in ranges {
                    range_length(range, pages)?;
                }
                (ranges.len(), Box::new(ranges.iter().cloned()))
            }
        };

        let output = StagedDirectory::new(destination)?;
        let width = 3.max(parts.ilog10() as usize + 1);
        let mut output_bytes = 0_u64;
        for (index, range) in ranges.enumerate() {
            let part = output
                .path()
                .join(format!("part-{:0width$}.pdf", index + 1));
            let selection = format!("{}-{}", range.start(), range.end());
            operation.copy_pages(&input, &selection, &part)?;
            operation.validate_pages(&part, range_length(&range, pages)?)?;
            output_bytes = output_bytes.checked_add(fs::metadata(&part)?.len()).ok_or(
                PdfError::InvalidOutput("split output size exceeds the supported limit"),
            )?;
        }
        operation.check_active()?;
        Ok(SplitResult {
            output_bytes,
            directory: output.publish()?,
            parts,
        })
    }

    /// Remove inclusive, one-based ranges while preserving the order of retained pages.
    pub fn remove_pages(
        &self,
        input: &Path,
        ranges: &[RangeInclusive<u32>],
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, pages) = operation.prepare_edit(input, &output)?;
        let removed = normalized_ranges(ranges, pages)?;
        let kept_pages = pages
            - removed
                .iter()
                .map(|(start, end)| end - start + 1)
                .sum::<u32>();
        if kept_pages == 0 {
            return Err(PdfError::InvalidInput(
                "a PDF must retain at least one page",
            ));
        }

        let mut next_kept = 1_u64;
        let mut selection = Vec::new();
        for (start, end) in removed {
            if next_kept < u64::from(start) {
                selection.push(format!("{next_kept}-{}", start - 1));
            }
            next_kept = u64::from(end) + 1;
        }
        if next_kept <= u64::from(pages) {
            selection.push(format!("{next_kept}-{pages}"));
        }

        operation.edit_page_selection(&source, &selection.join(","), output.path())?;
        operation.publish(output, kept_pages)
    }

    /// Reorder all pages according to an explicit one-based permutation.
    pub fn reorder_pages(
        &self,
        input: &Path,
        order: &[u32],
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, pages) = operation.prepare_edit(input, &output)?;
        if order.len() != pages as usize {
            return Err(PdfError::InvalidInput(
                "the page order must include every page exactly once",
            ));
        }
        let mut seen = vec![false; order.len()];
        let mut selection = Vec::with_capacity(order.len());
        for &page in order {
            let index = page
                .checked_sub(1)
                .and_then(|index| seen.get_mut(index as usize));
            let Some(seen_page) = index else {
                return Err(PdfError::InvalidInput(
                    "the page order contains a page outside the input",
                ));
            };
            if std::mem::replace(seen_page, true) {
                return Err(PdfError::InvalidInput(
                    "the page order contains a duplicate page",
                ));
            }
            selection.push(page.to_string());
        }
        operation.edit_page_selection(&source, &selection.join(","), output.path())?;
        operation.publish(output, pages)
    }

    /// Rotate selected pages relative to their current orientation.
    /// An absent range selection rotates the entire document.
    pub fn rotate_pages(
        &self,
        input: &Path,
        rotation: ClockwiseRotation,
        ranges: Option<&[RangeInclusive<u32>]>,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, pages) = operation.prepare_edit(input, &output)?;

        let mut option = format!("--rotate=+{}", rotation as u16);
        if let Some(ranges) = ranges {
            let ranges = normalized_ranges(ranges, pages)?;
            option.push(':');
            option.push_str(&format_ranges(&ranges));
        }
        operation.expect_success([
            qpdf_path(&source)?,
            qpdf_path(output.path())?,
            OsStr::new(&option),
        ])?;
        operation.publish(output, pages)
    }

    /// Copy selected pages once, using their source order, after the chosen
    /// original page. A position of zero inserts before the first page.
    pub fn duplicate_pages(
        &self,
        input: &Path,
        ranges: &[RangeInclusive<u32>],
        after: u32,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, pages) = operation.prepare_edit(input, &output)?;
        let [before, remainder] = insertion_segments(after, pages)?;
        let copied = normalized_ranges(ranges, pages)?;
        let expected = pages
            .checked_add(copied.iter().map(|(start, end)| end - start + 1).sum())
            .ok_or(PdfError::InvalidInput("too many pages in the result"))?;
        let selection = [before, Some(format_ranges(&copied)), remainder]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(",");
        operation.edit_page_selection(&source, &selection, output.path())?;
        operation.publish(output, expected)
    }

    /// Insert pages from a second PDF after a page in the base document.
    /// Position zero prepends, and an absent selection takes all source pages.
    pub fn insert_pages(
        &self,
        base: &Path,
        donor: &Path,
        ranges: Option<&[RangeInclusive<u32>]>,
        after: u32,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (base, pages) = operation.prepare_edit(base, &output)?;
        let segments = insertion_segments(after, pages)?;
        let (donor, _) = operation.snapshot_input(donor, output.path())?;
        let (_, donor_pages) = operation.inspect_input(&donor, 2)?;
        operation.reject_signatures(&donor)?;
        let (selection, count) = if let Some(ranges) = ranges {
            let selected = normalized_ranges(ranges, donor_pages)?;
            let count = selected.iter().map(|(start, end)| end - start + 1).sum();
            (format_ranges(&selected), count)
        } else {
            ("1-z".to_owned(), donor_pages)
        };
        let expected = pages
            .checked_add(count)
            .ok_or(PdfError::InvalidInput("too many pages in the result"))?;

        operation.insert_page_selection(&base, &donor, &selection, &segments, output.path())?;
        operation.publish(output, expected)
    }

    /// Insert blank pages before or after a page in the original PDF.
    pub fn insert_blank_pages(
        &self,
        input: &Path,
        blank: BlankPages,
        placement: PagePlacement,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        if [blank.width_points, blank.height_points]
            .iter()
            .any(|value| !(3.0..=14_400.0).contains(value))
        {
            return Err(PdfError::InvalidInput(
                "blank page dimensions must be between 3 and 14400 points",
            ));
        }
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, pages) = operation.prepare_edit(input, &output)?;
        let after = match placement {
            PagePlacement::Before(page) if page.get() <= pages => page.get() - 1,
            PagePlacement::After(page) if page.get() <= pages => page.get(),
            _ => {
                return Err(PdfError::InvalidInput(
                    "the insertion page is outside the input",
                ));
            }
        };
        let segments = insertion_segments(after, pages)?;
        let expected = pages
            .checked_add(u32::from(blank.count.get()))
            .ok_or(PdfError::InvalidInput("too many pages in the result"))?;

        let staging = output
            .path()
            .parent()
            .ok_or(PdfError::InvalidOutput("staging directory is missing"))?;
        let donor = operation.write_blank_pdf(blank, staging)?;
        operation.insert_page_selection(&source, &donor, "1-z", &segments, output.path())?;
        operation.publish(output, expected)
    }

    /// Reverse an inclusive range in place within the output order.
    /// An absent range reverses the whole document.
    pub fn reverse_pages(
        &self,
        input: &Path,
        range: Option<&RangeInclusive<u32>>,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, pages) = operation.prepare_edit(input, &output)?;
        let selection = if let Some(range) = range {
            range_length(range, pages)?;
            let (first, last) = (*range.start(), *range.end());
            let before = (first > 1).then(|| format!("1-{}", first - 1));
            let after = (last < pages).then(|| format!("{}-{pages}", last + 1));
            [before, Some(format!("{last}-{first}")), after]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(",")
        } else {
            "z-1".to_owned()
        };

        operation.edit_page_selection(&source, &selection, output.path())?;
        operation.publish(output, pages)
    }

    fn operation<'a>(&'a self, cancelled: &'a dyn Fn() -> bool) -> Result<Operation<'a>, PdfError> {
        let deadline = Instant::now()
            .checked_add(self.timeout)
            .ok_or(PdfError::InvalidInput("timeout is too large"))?;
        Ok(Operation {
            qpdf: self,
            cancelled,
            deadline,
        })
    }
}

struct Operation<'a> {
    qpdf: &'a Qpdf,
    cancelled: &'a dyn Fn() -> bool,
    deadline: Instant,
}

impl Operation<'_> {
    fn inspect_input(&self, input: &Path, number: usize) -> Result<(PathBuf, u32), PdfError> {
        let inspect = || {
            let path = input.canonicalize()?;
            if !fs::metadata(&path)?.is_file() {
                return Err(PdfError::InvalidInput("input must be a regular file"));
            }
            let (status, _) = self.run([OsStr::new("--is-encrypted"), qpdf_path(&path)?])?;
            match status.code() {
                Some(0) => return Err(PdfError::Encrypted { input: number }),
                Some(2) => {}
                _ => return Err(PdfError::EngineFailed(status)),
            }
            self.expect_success([OsStr::new("--check"), qpdf_path(&path)?])?;
            let pages = self.count_pages(&path)?;
            Ok((path, pages))
        };
        inspect().map_err(|error| match error {
            PdfError::Cancelled | PdfError::Timeout | PdfError::Encrypted { .. } => error,
            source => PdfError::InputFailed {
                input: number,
                source: Box::new(source),
            },
        })
    }

    fn prepare_export(
        &self,
        input: &Path,
        staging_path: &Path,
    ) -> Result<(tempfile::TempPath, u32), PdfError> {
        let (source, _) = self.snapshot_with_limit(input, staging_path, MAX_CONVERSION_INPUT)?;
        let (_, pages) = self.inspect_input(&source, 1)?;
        Ok((source, pages))
    }

    fn prepare_edit(
        &self,
        input: &Path,
        output: &StagedOutput,
    ) -> Result<(tempfile::TempPath, u32), PdfError> {
        let (source, _) = self.snapshot_input(input, output.path())?;
        let (_, pages) = self.inspect_input(&source, 1)?;
        self.reject_signatures(&source)?;
        Ok((source, pages))
    }

    fn insert_page_selection(
        &self,
        base: &Path,
        donor: &Path,
        selection: &str,
        [before, remainder]: &[Option<String>; 2],
        output: &Path,
    ) -> Result<(), PdfError> {
        let mut args = vec![qpdf_path(base)?, OsStr::new("--pages")];
        if let Some(before) = before {
            args.extend([OsStr::new("."), OsStr::new(before)]);
        }
        args.extend([qpdf_path(donor)?, OsStr::new(selection)]);
        if let Some(remainder) = remainder {
            args.extend([OsStr::new("."), OsStr::new(remainder)]);
        }
        args.extend([OsStr::new("--"), qpdf_path(output)?]);
        self.expect_success(args)?;
        Ok(())
    }

    fn write_blank_pdf(
        &self,
        blank: BlankPages,
        staging: &Path,
    ) -> Result<tempfile::TempPath, PdfError> {
        let mut file = tempfile::NamedTempFile::new_in(staging)?;
        let mut writer = BufWriter::new(file.as_file_mut());
        let count = u32::from(blank.count.get());
        let mut offsets = Vec::with_capacity(count as usize + 2);
        writer.write_all(b"%PDF-1.4\n")?;
        offsets.push(writer.stream_position()?);
        writer.write_all(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")?;

        offsets.push(writer.stream_position()?);
        writeln!(writer, "2 0 obj\n<< /Type /Pages /Count {count} /Kids [")?;
        for page in 3..count + 3 {
            self.check_active()?;
            write!(writer, "{page} 0 R ")?;
        }
        writer.write_all(b"] >>\nendobj\n")?;

        let width = blank.width_points;
        let height = blank.height_points;
        for page in 3..count + 3 {
            self.check_active()?;
            offsets.push(writer.stream_position()?);
            writeln!(
                writer,
                "{page} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width:.3} {height:.3}] /Resources <<>> >>\nendobj"
            )?;
        }

        let xref = writer.stream_position()?;
        let size = count + 3;
        writeln!(writer, "xref\n0 {size}\n0000000000 65535 f ")?;
        for offset in offsets {
            writeln!(writer, "{offset:010} 00000 n ")?;
        }
        writeln!(
            writer,
            "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
        )?;
        writer.flush()?;
        drop(writer);
        Ok(file.into_temp_path())
    }

    fn edit_page_selection(
        &self,
        input: &Path,
        selection: &str,
        output: &Path,
    ) -> Result<(), PdfError> {
        self.expect_success([
            qpdf_path(input)?,
            OsStr::new("--pages"),
            OsStr::new("."),
            OsStr::new(selection),
            OsStr::new("--"),
            qpdf_path(output)?,
        ])?;
        Ok(())
    }

    fn copy_pages(&self, input: &Path, selection: &str, output: &Path) -> Result<(), PdfError> {
        self.expect_success([
            OsStr::new("--empty"),
            OsStr::new("--pages"),
            qpdf_path(input)?,
            OsStr::new(selection),
            OsStr::new("--"),
            qpdf_path(output)?,
        ])?;
        Ok(())
    }

    fn count_pages(&self, path: &Path) -> Result<u32, PdfError> {
        let stdout = self.expect_success([OsStr::new("--show-npages"), qpdf_path(path)?])?;
        let count = std::str::from_utf8(&stdout)
            .ok()
            .and_then(|text| text.trim().parse().ok());
        count
            .filter(|pages| *pages > 0)
            .ok_or(PdfError::InvalidOutput("could not verify PDF page count"))
    }

    fn snapshot_input(
        &self,
        input: &Path,
        staging_path: &Path,
    ) -> Result<(tempfile::TempPath, u64), PdfError> {
        self.snapshot_with_limit(input, staging_path, u64::MAX)
    }

    fn snapshot_with_limit(
        &self,
        input: &Path,
        staging_path: &Path,
        limit: u64,
    ) -> Result<(tempfile::TempPath, u64), PdfError> {
        let input = input.canonicalize()?;
        let metadata = fs::metadata(&input)?;
        if !metadata.is_file() {
            return Err(PdfError::InvalidInput("input must be a regular file"));
        }
        if metadata.len() > limit {
            return Err(PdfError::InvalidInput(
                "The input exceeds the conversion size limit",
            ));
        }
        let directory = staging_path
            .parent()
            .ok_or(PdfError::InvalidOutput("staging directory is missing"))?;
        let mut snapshot = tempfile::NamedTempFile::new_in(directory)?;
        let mut file = fs::File::open(input)?;
        let mut chunk = [0; 64 * 1024];
        let mut size = 0_u64;
        loop {
            self.check_active()?;
            let read = file.read(&mut chunk)?;
            if read == 0 {
                break;
            }
            size += read as u64;
            if size > limit {
                return Err(PdfError::InvalidInput(
                    "The input exceeds the conversion size limit",
                ));
            }
            snapshot.write_all(&chunk[..read])?;
        }
        Ok((snapshot.into_temp_path(), size))
    }

    fn reject_signatures(&self, path: &Path) -> Result<(), PdfError> {
        let document = self.document_objects(path)?;
        let objects = document["qpdf"][1]
            .as_object()
            .ok_or(PdfError::InvalidInput(
                "could not inspect PDF signature metadata",
            ))?;
        if objects.values().any(has_signature) {
            return Err(PdfError::SignedDocument);
        }
        Ok(())
    }

    fn document_objects(&self, path: &Path) -> Result<serde_json::Value, PdfError> {
        let (status, metadata) = self.run_with_limit(
            [
                OsStr::new("--json=2"),
                OsStr::new("--json-key=qpdf"),
                OsStr::new("--json-stream-data=none"),
                qpdf_path(path)?,
            ],
            DOCUMENT_INSPECTION_LIMIT + 1,
        )?;
        if !status.success() {
            return Err(PdfError::EngineFailed(status));
        }
        if metadata.len() as u64 > DOCUMENT_INSPECTION_LIMIT {
            return Err(PdfError::InspectionLimit);
        }
        let document: serde_json::Value = serde_json::from_slice(&metadata)
            .map_err(|_| PdfError::InvalidInput("could not inspect PDF document objects"))?;
        Ok(document)
    }

    fn validate_pages(&self, path: &Path, expected_pages: u32) -> Result<(), PdfError> {
        self.expect_success([OsStr::new("--check"), qpdf_path(path)?])?;
        if self.count_pages(path)? != expected_pages {
            return Err(PdfError::InvalidOutput(
                "PDF page count differs from the requested result",
            ));
        }
        self.check_active()
    }

    fn publish(&self, output: StagedOutput, expected_pages: u32) -> Result<PdfResult, PdfError> {
        let (path, output_bytes) = output.validate_and_publish(|path| {
            self.validate_pages(path, expected_pages)?;
            Ok::<_, PdfError>(fs::metadata(path)?.len())
        })?;
        Ok(PdfResult {
            path,
            pages: expected_pages,
            output_bytes,
        })
    }

    fn check_active(&self) -> Result<(), PdfError> {
        if (self.cancelled)() {
            Err(PdfError::Cancelled)
        } else if Instant::now() >= self.deadline {
            Err(PdfError::Timeout)
        } else {
            Ok(())
        }
    }

    fn expect_success<'a>(
        &self,
        args: impl IntoIterator<Item = &'a OsStr>,
    ) -> Result<Vec<u8>, PdfError> {
        let (status, stdout) = self.run(args)?;
        if status.success() {
            Ok(stdout)
        } else {
            Err(PdfError::EngineFailed(status))
        }
    }

    fn run<'a>(
        &self,
        args: impl IntoIterator<Item = &'a OsStr>,
    ) -> Result<(ExitStatus, Vec<u8>), PdfError> {
        self.run_with_limit(args, CAPTURE_LIMIT)
    }

    fn run_with_limit<'a>(
        &self,
        args: impl IntoIterator<Item = &'a OsStr>,
        limit: u64,
    ) -> Result<(ExitStatus, Vec<u8>), PdfError> {
        let mut command = Command::new(&self.qpdf.executable);
        command.args(args).env("QPDF_ZOPFLI", "disabled");
        self.run_command(&mut command, limit)
    }

    fn run_command(
        &self,
        command: &mut Command,
        limit: u64,
    ) -> Result<(ExitStatus, Vec<u8>), PdfError> {
        self.run_command_with_input(command, limit, None)
    }

    fn run_command_with_input(
        &self,
        command: &mut Command,
        limit: u64,
        input: Option<&[u8]>,
    ) -> Result<(ExitStatus, Vec<u8>), PdfError> {
        self.check_active()?;
        command
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        if let Some(input) = input
            && let Err(error) = child
                .stdin
                .take()
                .expect("converter stdin is piped")
                .write_all(input)
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error.into());
        }
        let stdout = child
            .stdout
            .take()
            .expect("the converter was spawned with a stdout pipe");
        let capture = match thread::Builder::new().spawn(move || limited_capture(stdout, limit)) {
            Ok(capture) => capture,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error.into());
            }
        };

        // The capture thread drains
        // the pipe while the owner polls cancellation and reaps the child.
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => {
                    if let Err(error) = self.check_active() {
                        break Err(error);
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(error) => break Err(error.into()),
            }
        };
        if status.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let stdout = capture
            .join()
            .map_err(|_| io::Error::other("converter output reader failed"))?;
        Ok((status?, stdout?))
    }
}

fn insertion_segments(after: u32, pages: u32) -> Result<[Option<String>; 2], PdfError> {
    if after > pages {
        return Err(PdfError::InvalidInput(
            "the insertion position is outside the input",
        ));
    }
    Ok([
        (after > 0).then(|| format!("1-{after}")),
        (after < pages).then(|| format!("{}-{pages}", after + 1)),
    ])
}

fn format_ranges(ranges: &[(u32, u32)]) -> String {
    ranges
        .iter()
        .map(|(start, end)| format!("{start}-{end}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn normalized_ranges(
    ranges: &[RangeInclusive<u32>],
    pages: u32,
) -> Result<Vec<(u32, u32)>, PdfError> {
    if ranges.is_empty() {
        return Err(PdfError::InvalidInput("select at least one page range"));
    }
    let mut sorted = Vec::with_capacity(ranges.len());
    for range in ranges {
        range_length(range, pages)?;
        sorted.push((*range.start(), *range.end()));
    }
    sorted.sort_unstable();

    let mut merged: Vec<(u32, u32)> = Vec::with_capacity(sorted.len());
    for (start, end) in sorted {
        if let Some(previous) = merged.last_mut()
            && start <= previous.1.saturating_add(1)
        {
            previous.1 = previous.1.max(end);
        } else {
            merged.push((start, end));
        }
    }
    Ok(merged)
}

fn range_length(range: &RangeInclusive<u32>, pages: u32) -> Result<u32, PdfError> {
    let (start, end) = (*range.start(), *range.end());
    if start == 0 || range.is_empty() || end > pages {
        return Err(PdfError::InvalidInput(
            "page range is outside the input or reversed",
        ));
    }
    Ok(end - start + 1)
}

pub(crate) fn qpdf_path(path: &Path) -> Result<&OsStr, PdfError> {
    #[cfg(windows)]
    let path = {
        use std::path::{Component, Prefix};

        let path = dunce::simplified(path);
        if let Some(Component::Prefix(prefix)) = path.components().next()
            && matches!(
                prefix.kind(),
                Prefix::Verbatim(_)
                    | Prefix::VerbatimDisk(_)
                    | Prefix::VerbatimUNC(..)
                    | Prefix::DeviceNS(_)
            )
        {
            return Err(PdfError::InvalidInput(
                "QPDF requires a standard Windows file path. Use a local folder with a shorter path.",
            ));
        }
        path
    };
    Ok(path.as_os_str())
}

fn limited_capture(mut stdout: impl Read, limit: u64) -> io::Result<Vec<u8>> {
    let mut captured = Vec::new();
    (&mut stdout).take(limit).read_to_end(&mut captured)?;
    io::copy(&mut stdout, &mut io::sink())?;
    Ok(captured)
}

fn has_signature(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(dictionary) => {
            dictionary.contains_key("/ByteRange")
                || matches!(
                    dictionary.get("/Type").and_then(serde_json::Value::as_str),
                    Some("/Sig" | "/DocTimeStamp")
                )
                || dictionary.values().any(has_signature)
        }
        serde_json::Value::Array(entries) => entries.iter().any(has_signature),
        _ => false,
    }
}
