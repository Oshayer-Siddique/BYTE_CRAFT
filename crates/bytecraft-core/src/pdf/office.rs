use super::{PdfError, PdfResult, Qpdf, StagedOutput, qpdf_path};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::Duration,
};
use url::Url;

pub const OFFICE_EXTENSIONS: &[&str] = &[
    "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp",
];
const OLE: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
const MAX_SOURCE: u64 = 64 * 1024 * 1024;
const MAX_OUTPUT: u64 = 128 * 1024 * 1024;
const MAX_PAGES: u32 = 2_000;

fn office_extension(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?;
    OFFICE_EXTENSIONS
        .iter()
        .copied()
        .find(|name| extension.eq_ignore_ascii_case(name))
}

pub fn is_office_path(path: &Path) -> bool {
    office_extension(path).is_some()
}

impl Qpdf {
    pub fn office_to_pdf(
        &self,
        input: &Path,
        soffice: &Path,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let extension = office_extension(input)
            .ok_or(PdfError::InvalidInput("Choose a supported Office document"))?;
        let filter = match extension {
            "doc" | "docx" | "odt" => "pdf:writer_pdf_Export",
            "xls" | "xlsx" | "ods" => "pdf:calc_pdf_Export",
            _ => "pdf:impress_pdf_Export",
        };
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let directory = tempfile::tempdir_in(
            output
                .path()
                .parent()
                .expect("staged output has a directory"),
        )?;
        let working = directory.path();
        let source = working.join(format!("document.{extension}"));
        let (snapshot, _) = operation.snapshot_with_limit(input, &source, MAX_SOURCE)?;
        let mut magic = [0; 8];
        let input_len = File::open(&snapshot)?.take(8).read(&mut magic)?;
        let legacy = matches!(extension, "doc" | "xls" | "ppt");
        if input_len < magic.len()
            || (legacy && magic != OLE)
            || (!legacy && !magic.starts_with(b"PK\x03\x04"))
        {
            return Err(PdfError::InvalidInput(
                "The file contents do not match the Office document type",
            ));
        }
        snapshot
            .persist_noclobber(&source)
            .map_err(|error| error.error)?;

        let exported = working.join("document.pdf");
        let mut command = office_command(soffice, working, &working.join("profile"))?;
        command
            .args(["--convert-to", filter, "--outdir"])
            .arg(qpdf_path(working)?)
            .arg(qpdf_path(&source)?);
        let status = run_office(|| operation.check_active(), &mut command, working)?;
        if !status.success() {
            return Err(PdfError::ExternalFailed {
                engine: "LibreOffice converter",
                status,
            });
        }
        let metadata = fs::symlink_metadata(&exported).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                PdfError::InvalidInput("LibreOffice did not export this document. Check whether it is damaged, password protected, or uses an unsupported format.")
            } else {
                error.into()
            }
        })?;
        if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_OUTPUT {
            return Err(PdfError::InvalidOutput(
                "LibreOffice returned an invalid or oversized PDF",
            ));
        }
        let pages = operation.count_pages(&exported)?;
        if pages > MAX_PAGES {
            return Err(PdfError::InvalidOutput(
                "Office export supports up to 2,000 PDF pages",
            ));
        }
        fs::copy(exported, output.path())?;
        operation.publish(output, pages)
    }
}

pub(crate) fn office_command(
    soffice: &Path,
    working: &Path,
    profile: &Path,
) -> Result<Command, PdfError> {
    let user = profile.join("user");
    fs::create_dir_all(&user)?;
    fs::write(
        user.join("registrymodifications.xcu"),
        include_str!("office/locked-profile.xcu"),
    )?;
    let profile_url = Url::from_directory_path(Path::new(qpdf_path(profile)?))
        .map_err(|()| PdfError::InvalidInput("Could not create an isolated LibreOffice profile"))?;
    let mut command = Command::new(soffice.canonicalize()?);
    command
        .arg(format!("-env:UserInstallation={profile_url}"))
        .args(["--headless", "--nologo", "--nodefault", "--norestore"])
        .current_dir(working)
        .env("SAL_USE_VCLPLUGIN", "svp")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    Ok(command)
}

pub(crate) fn run_office(
    check: impl Fn() -> Result<(), PdfError>,
    command: &mut Command,
    output_folder: &Path,
) -> Result<ExitStatus, PdfError> {
    check()?;
    #[cfg(windows)]
    let job = windows_job::new()?;
    let mut process = OfficeProcess {
        child: command.spawn()?,
        finished: false,
        #[cfg(windows)]
        job: Some(job),
    };
    #[cfg(windows)]
    windows_job::attach(process.job.as_ref().expect("job exists"), &process.child)?;
    loop {
        check()?;
        if let Some(status) = process.child.try_wait()? {
            process.finished = true;
            return Ok(status);
        }
        if fs::read_dir(output_folder)?
            .filter_map(Result::ok)
            .filter_map(|entry| entry.metadata().ok())
            .filter(|metadata| metadata.is_file())
            .map(|metadata| metadata.len())
            .fold(0_u64, u64::saturating_add)
            > MAX_OUTPUT + MAX_SOURCE
        {
            return Err(PdfError::InvalidOutput("Office export exceeds 128 MiB"));
        }
        thread::sleep(Duration::from_millis(25));
    }
}

struct OfficeProcess {
    child: Child,
    finished: bool,
    #[cfg(windows)]
    job: Option<std::os::windows::io::OwnedHandle>,
}

impl Drop for OfficeProcess {
    fn drop(&mut self) {
        #[cfg(windows)]
        drop(self.job.take());
        if !self.finished {
            #[cfg(target_os = "linux")]
            if let Some(pid) = rustix::process::Pid::from_raw(self.child.id() as i32) {
                let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[cfg(windows)]
mod windows_job {
    use std::{
        io,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::Child,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    pub(super) fn new() -> io::Result<OwnedHandle> {
        // SAFETY: Null parameters create a private, non-inheritable job handle.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: CreateJobObjectW returned a unique owned handle.
        let job = unsafe { OwnedHandle::from_raw_handle(handle) };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: The job and the correctly sized limits structure are both live.
        let applied = unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            )
        };
        if applied == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    pub(super) fn attach(job: &OwnedHandle, child: &Child) -> io::Result<()> {
        // SAFETY: Both borrowed handles remain live through the call.
        if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
