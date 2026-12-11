use super::{CAPTURE_LIMIT, Operation, PdfError, PdfResult, Qpdf, StagedOutput, qpdf_path};
use super::{DOCUMENT_INSPECTION_LIMIT, MAX_CONVERSION_INPUT, has_signature};
use serde_json::Value;
use std::{
    ffi::OsStr,
    io,
    path::Path,
    process::{Command, ExitStatus},
};

#[derive(Clone, Copy)]
pub enum PdfPrinting {
    None,
    Low,
    Full,
}

pub struct PdfProtection<'a> {
    pub open_password: &'a str,
    pub owner_password: &'a str,
    pub printing: PdfPrinting,
    pub allow_copy: bool,
    pub allow_changes: bool,
}

impl Qpdf {
    /// Create an AES-256 PDF with distinct opening and permissions passwords.
    pub fn protect(
        &self,
        input: &Path,
        settings: PdfProtection<'_>,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        validate_password(settings.open_password, false)?;
        validate_password(settings.owner_password, false)?;
        if settings.open_password == settings.owner_password {
            return Err(PdfError::InvalidInput(
                "Use different opening and owner passwords",
            ));
        }
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, pages) = operation.prepare_edit(input, &output)?;
        let print = match settings.printing {
            PdfPrinting::None => "none",
            PdfPrinting::Low => "low",
            PdfPrinting::Full => "full",
        };
        let copy = if settings.allow_copy { "y" } else { "n" };
        let changes = if settings.allow_changes {
            "all"
        } else {
            "none"
        };
        // The opening and owner passwords travel through an anonymous pipe.
        let arguments = format!(
            "--encrypt\n--user-password={}\n--owner-password={}\n--bits=256\n--print={print}\n--extract={copy}\n--modify={changes}\n--\n",
            settings.open_password, settings.owner_password,
        );
        let (status, _) = operation.secret_qpdf(
            [
                qpdf_path(&source)?,
                OsStr::new("@-"),
                qpdf_path(output.path())?,
            ],
            arguments.as_bytes(),
            CAPTURE_LIMIT,
        )?;
        if !status.success() {
            return Err(PdfError::EngineFailed(status));
        }

        let (path, output_bytes) = output.validate_and_publish(|path| {
            operation.check_password_pdf(path, settings.open_password)?;
            let (status, count) = operation.password_qpdf(
                path,
                settings.open_password,
                &["--show-npages"],
                CAPTURE_LIMIT,
            )?;
            if !status.success()
                || std::str::from_utf8(&count)
                    .ok()
                    .and_then(|text| text.trim().parse::<u32>().ok())
                    != Some(pages)
            {
                return Err(PdfError::InvalidOutput(
                    "Protected PDF page count differs from the source",
                ));
            }
            let (status, description) = operation.password_qpdf(
                path,
                settings.open_password,
                &["--json=2", "--json-key=encrypt"],
                16 * 1024,
            )?;
            let data: Value = serde_json::from_slice(&description).map_err(io::Error::other)?;
            let encryption = &data["encrypt"];
            let permissions = &encryption["capabilities"];
            if !status.success()
                || encryption["encrypted"] != true
                || encryption["userpasswordmatched"] != true
                || encryption["parameters"]["R"] != 6
                || ["filemethod", "streammethod", "stringmethod"]
                    .iter()
                    .any(|method| encryption["parameters"][method] != "AESv3")
                || permissions["extract"] != settings.allow_copy
                || permissions["modify"] != settings.allow_changes
                || permissions["printlow"] != !matches!(settings.printing, PdfPrinting::None)
                || permissions["printhigh"] != matches!(settings.printing, PdfPrinting::Full)
            {
                return Err(PdfError::InvalidOutput(
                    "Protected PDF encryption or permissions could not be verified",
                ));
            }
            let (owner, _) = operation.password_qpdf(
                path,
                settings.owner_password,
                &["--requires-password"],
                CAPTURE_LIMIT,
            )?;
            let (anonymous, _) =
                operation.run([OsStr::new("--requires-password"), qpdf_path(path)?])?;
            if owner.code() != Some(3) || anonymous.code() != Some(0) {
                return Err(PdfError::InvalidOutput(
                    "Protected PDF password requirements could not be verified",
                ));
            }
            operation.check_active()?;
            Ok(std::fs::metadata(path)?.len())
        })?;
        Ok(PdfResult {
            path,
            pages,
            output_bytes,
        })
    }
}

impl Qpdf {
    /// Remove encryption only after verifying the supplied opening or owner password.
    pub fn unlock(
        &self,
        input: &Path,
        password: &str,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        validate_password(password, true)?;
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, _) =
            operation.snapshot_with_limit(input, output.path(), MAX_CONVERSION_INPUT)?;
        let (status, _) =
            operation.password_qpdf(&source, password, &["--requires-password"], CAPTURE_LIMIT)?;
        match status.code() {
            Some(3) => {}
            Some(0) => {
                return Err(PdfError::InvalidInput(
                    "The supplied password did not unlock this PDF",
                ));
            }
            Some(2) => {
                operation.inspect_input(&source, 1)?;
                return Err(PdfError::InvalidInput("This PDF is already unencrypted"));
            }
            _ => {
                return Err(PdfError::InvalidInput(
                    "This PDF could not be opened with the supplied password or uses unsupported encryption",
                ));
            }
        }
        operation.check_password_pdf(&source, password)?;
        let (status, metadata) = operation.password_qpdf(
            &source,
            password,
            &["--json=2", "--json-key=qpdf", "--json-stream-data=none"],
            DOCUMENT_INSPECTION_LIMIT + 1,
        )?;
        if !status.success() {
            return Err(PdfError::EngineFailed(status));
        }
        if metadata.len() as u64 > DOCUMENT_INSPECTION_LIMIT {
            return Err(PdfError::InspectionLimit);
        }
        let data: Value = serde_json::from_slice(&metadata).map_err(io::Error::other)?;
        let objects = data["qpdf"][1].as_object().ok_or(PdfError::InvalidInput(
            "The protected PDF structure could not be inspected",
        ))?;
        if objects.values().any(has_signature) {
            return Err(PdfError::SignedDocument);
        }

        let (status, count) =
            operation.password_qpdf(&source, password, &["--show-npages"], CAPTURE_LIMIT)?;
        if !status.success() {
            return Err(PdfError::EngineFailed(status));
        }
        let pages = std::str::from_utf8(&count)
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok())
            .filter(|count| *count > 0)
            .ok_or(PdfError::InvalidInput(
                "Could not verify the input PDF page count",
            ))?;
        let line = format!("{password}\n");
        let (status, _) = operation.secret_qpdf(
            [
                OsStr::new("--password-file=-"),
                qpdf_path(&source)?,
                OsStr::new("--decrypt"),
                qpdf_path(output.path())?,
            ],
            line.as_bytes(),
            CAPTURE_LIMIT,
        )?;
        if !status.success() {
            return Err(PdfError::EngineFailed(status));
        }
        let (status, _) =
            operation.run([OsStr::new("--requires-password"), qpdf_path(output.path())?])?;
        if status.code() != Some(2) {
            return Err(PdfError::InvalidOutput(
                "The exported PDF is still encrypted",
            ));
        }
        operation.publish(output, pages)
    }
}

pub(super) fn validate_password(password: &str, allow_empty: bool) -> Result<(), PdfError> {
    if (!allow_empty && password.is_empty())
        || password.len() > 127
        || password.chars().any(char::is_control)
    {
        return Err(PdfError::InvalidInput(
            "Use a password up to 127 UTF-8 bytes with no control characters",
        ));
    }
    Ok(())
}

impl Operation<'_> {
    fn secret_qpdf<'a>(
        &self,
        args: impl IntoIterator<Item = &'a OsStr>,
        input: &[u8],
        limit: u64,
    ) -> Result<(ExitStatus, Vec<u8>), PdfError> {
        let mut command = Command::new(&self.qpdf.executable);
        command.args(args).env("QPDF_ZOPFLI", "disabled");
        self.run_command_with_input(&mut command, limit, Some(input))
    }

    fn password_qpdf(
        &self,
        path: &Path,
        password: &str,
        options: &[&str],
        limit: u64,
    ) -> Result<(ExitStatus, Vec<u8>), PdfError> {
        let args = std::iter::once(OsStr::new("--password-file=-"))
            .chain(options.iter().map(OsStr::new))
            .chain(std::iter::once(qpdf_path(path)?));
        let line = format!("{password}\n");
        self.secret_qpdf(args, line.as_bytes(), limit)
    }

    fn check_password_pdf(&self, path: &Path, password: &str) -> Result<(), PdfError> {
        let (status, _) = self.password_qpdf(path, password, &["--check"], CAPTURE_LIMIT)?;
        if !status.success() {
            return Err(PdfError::EngineFailed(status));
        }
        self.check_active()
    }
}
