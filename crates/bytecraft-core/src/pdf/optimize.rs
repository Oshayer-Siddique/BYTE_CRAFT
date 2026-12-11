use super::{PdfError, PdfResult, Qpdf, StagedOutput, has_signature, qpdf_path};
use serde_json::{Value, json};
use std::{
    ffi::{OsStr, OsString},
    io,
    path::Path,
};

#[derive(Debug, Clone, Copy, Default)]
pub struct OptimizeOptions {
    pub fast_web_view: bool,
    pub remove_metadata: bool,
}

const INVALID_METADATA: PdfError =
    PdfError::InvalidInput("could not inspect PDF document metadata");

impl Qpdf {
    /// Rewrite PDF structure and discard unreachable objects. A valid copy may be
    /// larger, particularly when fast web view adds linearization tables.
    pub fn optimize(
        &self,
        input: &Path,
        options: OptimizeOptions,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (snapshot, _) = operation.snapshot_input(input, output.path())?;
        let (source, pages) = operation.inspect_input(&snapshot, 1)?;
        let mut args = vec![
            OsString::from("--object-streams=generate"),
            OsString::from("--recompress-flate"),
            OsString::from("--compression-level=9"),
        ];
        let document = operation.document_objects(&source)?;
        let objects = document["qpdf"][1].as_object().ok_or(INVALID_METADATA)?;
        if objects.values().any(has_signature) {
            return Err(PdfError::SignedDocument);
        }
        let patch = if options.remove_metadata {
            let (trailer, catalog_key, catalog) = metadata_locations(&document)?;
            let mut trailer = trailer.clone();
            let mut catalog = catalog.clone();
            trailer
                .as_object_mut()
                .ok_or(INVALID_METADATA)?
                .remove("/Info");
            catalog
                .as_object_mut()
                .ok_or(INVALID_METADATA)?
                .remove("/Metadata");
            let directory = output
                .path()
                .parent()
                .ok_or(PdfError::InvalidOutput("staging directory is missing"))?;
            let mut file = tempfile::NamedTempFile::new_in(directory)?;
            serde_json::to_writer(
                file.as_file_mut(),
                &json!({
                    "qpdf": [
                        document["qpdf"][0],
                        { "trailer": { "value": trailer }, (catalog_key): { "value": catalog } }
                    ]
                }),
            )
            .map_err(io::Error::other)?;
            Some(file.into_temp_path())
        } else {
            None
        };
        if let Some(patch) = &patch {
            let mut update = OsString::from("--update-from-json=");
            update.push(qpdf_path(patch)?);
            args.push(update);
        }
        if options.fast_web_view {
            args.push(OsString::from("--linearize"));
        }
        args.extend([
            qpdf_path(&source)?.to_owned(),
            qpdf_path(output.path())?.to_owned(),
        ]);
        operation.expect_success(args.iter().map(OsString::as_os_str))?;

        if options.fast_web_view {
            let status = operation.expect_success([
                OsStr::new("--check-linearization"),
                qpdf_path(output.path())?,
            ])?;
            if !String::from_utf8_lossy(&status)
                .trim_end()
                .ends_with("no linearization errors")
            {
                return Err(PdfError::InvalidOutput("fast web view verification failed"));
            }
        }
        if options.remove_metadata {
            let verified = operation.document_objects(output.path())?;
            let (trailer, _, catalog) = metadata_locations(&verified)?;
            if !trailer["/Info"].is_null() || !catalog["/Metadata"].is_null() {
                return Err(PdfError::InvalidOutput(
                    "document metadata remains in the output",
                ));
            }
        }
        operation.publish(output, pages)
    }
}

pub(super) fn metadata_locations(document: &Value) -> Result<(&Value, String, &Value), PdfError> {
    let objects = &document["qpdf"][1];
    let trailer = &objects["trailer"]["value"];
    let root = trailer["/Root"].as_str().ok_or(INVALID_METADATA)?;
    let catalog_key = format!("obj:{root}");
    let catalog = &objects[&catalog_key]["value"];
    if !catalog.is_object() {
        return Err(INVALID_METADATA);
    }
    Ok((trailer, catalog_key, catalog))
}
