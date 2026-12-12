use super::{Operation, PdfError, PdfResult, Qpdf, StagedOutput, geometry::PageObjects};
use serde_json::{Map, Value, json};
use std::path::Path;

const WATERMARK: &str = "/ByteCraftWatermark";

impl Qpdf {
    /// Remove watermark annotations and isolated, tagged ByteCraft watermark layers.
    pub fn remove_watermarks(
        &self,
        input: &Path,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, pages) = operation.prepare_edit(input, &output)?;
        let document = PageObjects::read(&operation, &source, pages)?;
        let changes = removal_changes(&operation, &document)?;
        if changes.is_empty() {
            return Err(PdfError::InvalidInput(
                "No removable watermark found. Only PDF watermark annotations and supported ByteCraft layers can be removed.",
            ));
        }
        document.write_patch(&operation, &source, changes, output.path())?;
        let result = PageObjects::read(&operation, output.path(), pages)?;
        if !removal_changes(&operation, &result)?.is_empty() {
            return Err(PdfError::InvalidOutput(
                "Could not verify watermark removal",
            ));
        }
        operation.publish(output, pages)
    }
}

pub(super) fn tag_stamp(
    operation: &Operation<'_>,
    stamp: &Path,
    pages: u32,
    destination: &Path,
) -> Result<(), PdfError> {
    let document = PageObjects::read(operation, stamp, pages)?;
    let mut changes = Map::new();
    for id in &document.pages {
        operation.check_active()?;
        let mut page = document.dictionary(id)?.clone();
        let mut resources = document
            .inherited(id, "/Resources")?
            .and_then(Value::as_object)
            .cloned()
            .ok_or(PdfError::InvalidOutput("Watermark resources are missing"))?;
        // QPDF carries page resources into the isolated overlay Form XObject.
        resources.insert(WATERMARK.to_owned(), Value::Bool(true));
        page.insert("/Resources".to_owned(), Value::Object(resources));
        changes.insert(format!("obj:{id}"), json!({ "value": page }));
    }
    document.write_patch(operation, stamp, changes, destination)
}

fn removal_changes(
    operation: &Operation<'_>,
    document: &PageObjects,
) -> Result<Map<String, Value>, PdfError> {
    let mut changes = Map::new();
    for id in &document.pages {
        operation.check_active()?;
        let page = document.dictionary(id)?;
        let Some(annotations) = page.get("/Annots").filter(|value| !value.is_null()) else {
            continue;
        };
        let annotations = document
            .resolve(annotations)?
            .as_array()
            .ok_or(PdfError::InvalidInput("Invalid PDF annotation list"))?;
        let mut kept = Vec::new();
        for annotation in annotations {
            if document.resolve(annotation)?["/Subtype"] != "/Watermark" {
                kept.push(annotation.clone());
            }
        }
        if kept.len() != annotations.len() {
            let mut page = page.clone();
            page.insert("/Annots".to_owned(), Value::Array(kept));
            changes.insert(format!("obj:{id}"), json!({ "value": page }));
        }
    }
    for (id, entry) in &document.objects {
        operation.check_active()?;
        let Some(dict) = entry["stream"]["dict"].as_object() else {
            continue;
        };
        if dict.get("/Subtype").and_then(Value::as_str) != Some("/Form") {
            continue;
        }
        let Some(resources) = dict.get("/Resources") else {
            continue;
        };
        if document.resolve(resources)?[WATERMARK] == true {
            let mut dict = dict.clone();
            for key in ["/Length", "/Filter", "/DecodeParms", "/Metadata"] {
                dict.remove(key);
            }
            dict.insert("/Resources".into(), json!({}));
            changes.insert(
                id.clone(),
                json!({ "stream": { "dict": dict, "data": "" } }),
            );
        }
    }
    Ok(changes)
}
