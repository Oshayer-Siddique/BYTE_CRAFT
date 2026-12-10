use crate::output::StagedOutput;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const CAPTURE_LIMIT: u64 = 4096;

#[derive(Debug)]
pub enum PdfError {
    Io(io::Error),
    InvalidInput(&'static str),
    Encrypted { input: usize },
    InputFailed { input: usize, source: Box<Self> },
    EngineFailed(ExitStatus),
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
            Self::InputFailed { input, source } => write!(f, "input {input}: {source}"),
            Self::EngineFailed(status) => write!(f, "QPDF exited with {status}"),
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
    pub path: PathBuf,
    pub pages: u32,
}

pub struct Qpdf {
    executable: PathBuf,
    timeout: Duration,
}

impl Qpdf {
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
            args.push(path.into_os_string());
            args.push(OsString::from("1-z"));
        }
        args.push(OsString::from("--"));
        args.push(output.path().as_os_str().to_owned());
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
            let (start, end) = (*range.start(), *range.end());
            if start == 0 || range.is_empty() || end > pages {
                return Err(PdfError::InvalidInput(
                    "page range is outside the input or reversed",
                ));
            }
            expected_pages = expected_pages
                .checked_add(end - start + 1)
                .ok_or(PdfError::InvalidInput("too many selected pages"))?;
            selection.push(format!("{start}-{end}"));
        }

        let output = StagedOutput::new(destination)?;
        let selection = selection.join(",");
        operation.expect_success([
            OsStr::new("--empty"),
            OsStr::new("--pages"),
            input.as_os_str(),
            OsStr::new(&selection),
            OsStr::new("--"),
            output.path().as_os_str(),
        ])?;
        operation.publish(output, expected_pages)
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
            let (status, _) = self.run([OsStr::new("--is-encrypted"), path.as_os_str()])?;
            match status.code() {
                Some(0) => return Err(PdfError::Encrypted { input: number }),
                Some(2) => {}
                _ => return Err(PdfError::EngineFailed(status)),
            }
            self.expect_success([OsStr::new("--check"), path.as_os_str()])?;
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

    fn count_pages(&self, path: &Path) -> Result<u32, PdfError> {
        let stdout = self.expect_success([OsStr::new("--show-npages"), path.as_os_str()])?;
        let count = std::str::from_utf8(&stdout)
            .ok()
            .and_then(|text| text.trim().parse().ok());
        count
            .filter(|pages| *pages > 0)
            .ok_or(PdfError::InvalidOutput("could not verify PDF page count"))
    }

    fn publish(&self, output: StagedOutput, expected_pages: u32) -> Result<PdfResult, PdfError> {
        let (path, pages) = output.validate_and_publish(|path| {
            self.expect_success([OsStr::new("--check"), path.as_os_str()])?;
            let pages = self.count_pages(path)?;
            if pages != expected_pages {
                return Err(PdfError::InvalidOutput(
                    "PDF page count differs from the requested result",
                ));
            }
            self.check_active()?;
            Ok(pages)
        })?;
        Ok(PdfResult { path, pages })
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
        self.check_active()?;
        let mut command = Command::new(&self.qpdf.executable);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let stdout = child
            .stdout
            .take()
            .expect("QPDF was spawned with a stdout pipe");
        let capture = match thread::Builder::new().spawn(move || limited_capture(stdout)) {
            Ok(capture) => capture,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error.into());
            }
        };

        // QPDF performs these operations in-process. The capture thread drains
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
            .map_err(|_| io::Error::other("QPDF output reader failed"))?;
        Ok((status?, stdout?))
    }
}

fn limited_capture(mut stdout: impl Read) -> io::Result<Vec<u8>> {
    let mut captured = Vec::new();
    (&mut stdout)
        .take(CAPTURE_LIMIT)
        .read_to_end(&mut captured)?;
    io::copy(&mut stdout, &mut io::sink())?;
    Ok(captured)
}
