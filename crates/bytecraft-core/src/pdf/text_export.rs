use super::{PdfError, Qpdf, StagedOutput, qpdf_path};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const MAX_TEXT_BYTES: u64 = 32 * 1024 * 1024;
const MAX_PAGES: u32 = 2_000;

#[derive(Debug, PartialEq, Eq)]
pub struct ExportedText {
    pub path: PathBuf,
    pub output_bytes: u64,
}

impl Qpdf {
    /// Extract selectable UTF-8 text. Form feeds can mark the original page boundaries.
    pub fn export_text(
        &self,
        input: &Path,
        page_breaks: bool,
        pdftotext: &Path,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<ExportedText, PdfError> {
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, pages) = operation.prepare_export(input, output.path())?;
        if pages > MAX_PAGES {
            return Err(PdfError::InvalidInput(
                "Text export supports up to 2,000 pages",
            ));
        }
        let mut command = Command::new(pdftotext.canonicalize()?);
        command.args(["-enc", "UTF-8", "-eol", "unix"]);
        if !page_breaks {
            command.arg("-nopgbrk");
        }
        command.arg(qpdf_path(&source)?).arg("-");
        let (status, bytes) = operation.run_command(&mut command, MAX_TEXT_BYTES + 1)?;
        if !status.success() {
            return Err(PdfError::ExternalFailed {
                engine: "Poppler text extractor",
                status,
            });
        }
        if bytes.len() as u64 > MAX_TEXT_BYTES {
            return Err(PdfError::InvalidOutput("Extracted text exceeds 32 MiB"));
        }
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| PdfError::InvalidOutput("Text extraction returned invalid UTF-8"))?;
        if !text
            .chars()
            .any(|value| !value.is_whitespace() && !value.is_control())
        {
            return Err(PdfError::InvalidInput(
                "This PDF has no selectable text. Scanned pages require OCR.",
            ));
        }
        fs::write(output.path(), &bytes)?;
        let expected = bytes.len() as u64;
        let (path, output_bytes) = output.validate_and_publish(|path| {
            operation.check_active()?;
            let output_bytes = fs::metadata(path)?.len();
            if output_bytes != expected {
                return Err(PdfError::InvalidOutput(
                    "Text output size changed during validation",
                ));
            }
            Ok(output_bytes)
        })?;
        Ok(ExportedText { path, output_bytes })
    }
}
