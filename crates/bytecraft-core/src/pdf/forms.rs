use super::{
    DOCUMENT_INSPECTION_LIMIT, ImageOverlay, Operation, OverlayPosition, PdfError, PdfResult, Qpdf,
    StagedOutput, qpdf_path,
};
use serde_json::{Map, Value, json};
use std::{
    ffi::{OsStr, OsString},
    io,
    path::Path,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormValue {
    Text(String),
    Checked(bool),
}

pub struct FormField {
    pub id: String,
    pub name: String,
    pub page: u32,
    pub value: FormValue,
}

pub struct FormEdit {
    pub id: String,
    pub value: FormValue,
}

pub struct FormSignature<'a> {
    pub image: ImageOverlay<'a>,
    pub position: OverlayPosition,
    pub browser: &'a Path,
}

struct Field {
    shown: FormField,
    widgets: Vec<String>,
}

const INVALID_FORM: PdfError = PdfError::InvalidInput("Could not inspect this PDF's form fields");

impl Qpdf {
    pub fn form_fields(
        &self,
        input: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<FormField>, PdfError> {
        let operation = self.operation(&cancelled)?;
        let (source, _) = operation.inspect_input(input, 1)?;
        let document = form_document(&operation, &source)?;
        Ok(fields(&document)?
            .into_iter()
            .map(|field| field.shown)
            .collect())
    }

    pub fn fill_and_sign(
        &self,
        input: &Path,
        edits: &[FormEdit],
        signature: Option<FormSignature<'_>>,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        if edits.is_empty() {
            let signature =
                signature.ok_or(PdfError::InvalidInput("Fill a field or place a signature"))?;
            return self.add_image(
                input,
                signature.position,
                signature.image,
                signature.browser,
                destination,
                cancelled,
            );
        }
        if edits.len() > 200 {
            return Err(PdfError::InvalidInput("Edit up to 200 form fields per job"));
        }
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, pages) = operation.prepare_edit(input, &output)?;
        let document = form_document(&operation, &source)?;
        let fields = fields(&document)?;
        let catalogue = &document["qpdf"][1];
        let root = catalogue["trailer"]["value"]["/Root"]
            .as_str()
            .ok_or(INVALID_FORM)?;
        let mut catalog = dictionary(catalogue, root)?.clone();
        let mut acro =
            resolve_dict(catalogue, catalog.get("/AcroForm").ok_or(INVALID_FORM)?)?.clone();
        acro.insert("/NeedAppearances".into(), json!(true));
        let mut patched = Map::new();
        if let Some(reference) = catalog["/AcroForm"].as_str() {
            patched.insert(format!("obj:{reference}"), json!({"value": acro}));
        } else {
            catalog.insert("/AcroForm".into(), json!(acro));
            patched.insert(format!("obj:{root}"), json!({"value": catalog}));
        }
        for edit in edits {
            operation.check_active()?;
            let field = fields
                .iter()
                .find(|field| field.shown.id == edit.id)
                .ok_or(INVALID_FORM)?;
            let id = format!("obj:{}", edit.id);
            let mut object = dictionary(catalogue, &edit.id)?.clone();
            match (&field.shown.value, &edit.value) {
                (FormValue::Text(_), FormValue::Text(value))
                    if value.len() <= 4096
                        && !value.chars().any(|ch| ch.is_control() && ch != '\n') =>
                {
                    object.insert("/V".into(), json!(format!("u:{value}")));
                }
                (FormValue::Checked(_), FormValue::Checked(checked)) => {
                    let mut on_value = None;
                    for widget in &field.widgets {
                        let original = dictionary(catalogue, widget)?;
                        let appearance = checkbox_on(catalogue, original).ok_or(INVALID_FORM)?;
                        let mut dict = original.clone();
                        if on_value.is_some_and(|old| old != appearance) {
                            return Err(INVALID_FORM);
                        }
                        on_value = Some(appearance);
                        let value = if *checked { appearance } else { "/Off" };
                        if widget == &edit.id {
                            object.insert("/AS".into(), json!(value));
                        } else {
                            dict.insert("/AS".into(), json!(value));
                            patched.insert(format!("obj:{widget}"), json!({"value": dict}));
                        }
                    }
                    object.insert(
                        "/V".into(),
                        json!(if *checked {
                            on_value.ok_or(INVALID_FORM)?
                        } else {
                            "/Off"
                        }),
                    );
                }
                _ => {
                    return Err(PdfError::InvalidInput(
                        "A field value is invalid or too long",
                    ));
                }
            }
            patched.insert(id, json!({"value": object}));
        }
        let directory = output.path().parent().expect("staging directory");
        let mut update = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer(
            update.as_file_mut(),
            &json!({"qpdf":[document["qpdf"][0], patched]}),
        )
        .map_err(io::Error::other)?;
        let update = update.into_temp_path();
        let mut argument = OsString::from("--update-from-json=");
        argument.push(qpdf_path(&update)?);
        let intermediate = tempfile::NamedTempFile::new_in(directory)?.into_temp_path();
        let filled = if signature.is_some() {
            intermediate.as_ref()
        } else {
            output.path()
        };
        operation.expect_success([
            qpdf_path(&source)?,
            qpdf_path(filled)?,
            &argument,
            OsStr::new("--generate-appearances"),
        ])?;
        operation.validate_pages(filled, pages)?;
        let verification = form_document(&operation, filled)?;
        let updated = fields_from_verified(&verification)?;
        for edit in edits {
            let old = fields
                .iter()
                .find(|field| field.shown.id == edit.id)
                .ok_or(INVALID_FORM)?;
            if !updated.iter().any(|new| {
                new.name == old.shown.name && new.page == old.shown.page && new.value == edit.value
            }) {
                return Err(PdfError::InvalidOutput(
                    "A filled form value could not be verified",
                ));
            }
        }
        if let Some(signature) = signature {
            return self.add_image(
                filled,
                signature.position,
                signature.image,
                signature.browser,
                destination,
                cancelled,
            );
        }
        operation.publish(output, pages)
    }
}

fn fields_from_verified(document: &Value) -> Result<Vec<FormField>, PdfError> {
    Ok(fields(document)?
        .into_iter()
        .map(|field| field.shown)
        .collect())
}

fn form_document(operation: &Operation<'_>, source: &Path) -> Result<Value, PdfError> {
    let (status, bytes) = operation.run_with_limit(
        [
            OsStr::new("--json=2"),
            OsStr::new("--json-key=acroform"),
            OsStr::new("--json-key=qpdf"),
            OsStr::new("--json-stream-data=none"),
            qpdf_path(source)?,
        ],
        DOCUMENT_INSPECTION_LIMIT + 1,
    )?;
    if !status.success() {
        return Err(PdfError::EngineFailed(status));
    }
    if bytes.len() as u64 > DOCUMENT_INSPECTION_LIMIT {
        return Err(PdfError::InspectionLimit);
    }
    serde_json::from_slice(&bytes).map_err(|error| io::Error::other(error).into())
}

fn dictionary<'a>(objects: &'a Value, reference: &str) -> Result<&'a Map<String, Value>, PdfError> {
    objects[format!("obj:{reference}")]["value"]
        .as_object()
        .ok_or(INVALID_FORM)
}

fn resolve_dict<'a>(
    objects: &'a Value,
    value: &'a Value,
) -> Result<&'a Map<String, Value>, PdfError> {
    if let Some(reference) = value.as_str() {
        dictionary(objects, reference)
    } else {
        value.as_object().ok_or(INVALID_FORM)
    }
}

fn checkbox_on<'a>(objects: &'a Value, widget: &'a Map<String, Value>) -> Option<&'a str> {
    let appearances = resolve_dict(objects, widget.get("/AP")?).ok()?;
    let normal = resolve_dict(objects, appearances.get("/N")?).ok()?;
    let mut states = normal
        .keys()
        .filter(|state| state.starts_with('/') && *state != "/Off");
    let on = states.next()?.as_str();
    states.next().is_none().then_some(on)
}

fn fields(document: &Value) -> Result<Vec<Field>, PdfError> {
    let data = &document["acroform"];
    if data["hasacroform"] == false {
        return Ok(Vec::new());
    }
    let catalogue = &document["qpdf"][1];
    let mut fields: Vec<Field> = Vec::new();
    for field in data["fields"].as_array().ok_or(INVALID_FORM)? {
        let flags = field["fieldflags"].as_u64().ok_or(INVALID_FORM)?;
        if flags & (1 | (1 << 13) | (1 << 20) | (1 << 25)) != 0 {
            continue;
        }
        let id = field["object"].as_str().ok_or(INVALID_FORM)?;
        let page = field["pageposfrom1"]
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .ok_or(INVALID_FORM)?;
        let widget = field["annotation"]["object"].as_str().ok_or(INVALID_FORM)?;
        let value = if field["istext"] == true {
            FormValue::Text(
                field["value"]
                    .as_str()
                    .and_then(|value| value.strip_prefix("u:"))
                    .unwrap_or("")
                    .to_owned(),
            )
        } else if field["ischeckbox"] == true
            && checkbox_on(catalogue, dictionary(catalogue, widget)?).is_some()
        {
            FormValue::Checked(field["value"].as_str().is_some_and(|value| value != "/Off"))
        } else {
            continue;
        };
        if let Some(previous) = fields.iter_mut().find(|field| field.shown.id == id) {
            previous.widgets.push(widget.to_owned());
        } else {
            fields.push(Field {
                shown: FormField {
                    id: id.to_owned(),
                    page,
                    value,
                    name: field["fullname"]
                        .as_str()
                        .filter(|name| !name.is_empty())
                        .unwrap_or(id)
                        .to_owned(),
                },
                widgets: vec![widget.to_owned()],
            });
        }
    }
    if fields.len() > 200 {
        return Err(PdfError::InvalidInput(
            "This form exceeds 200 supported fields",
        ));
    }
    Ok(fields)
}
