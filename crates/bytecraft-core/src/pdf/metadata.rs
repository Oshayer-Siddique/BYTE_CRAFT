use super::{PdfError, PdfResult, Qpdf, StagedOutput, optimize::metadata_locations, qpdf_path};
use serde_json::{Map, Value, json};
use std::{ffi::OsString, io, path::Path};

const INVALID_INFO: PdfError =
    PdfError::InvalidInput("Could not inspect the PDF information dictionary");

#[derive(Clone, Copy, Debug)]
pub enum MetadataField {
    Title,
    Author,
    Subject,
    Keywords,
    Creator,
    Producer,
    Created,
    Modified,
}

impl MetadataField {
    pub const ALL: [Self; 8] = [
        Self::Title,
        Self::Author,
        Self::Subject,
        Self::Keywords,
        Self::Creator,
        Self::Producer,
        Self::Created,
        Self::Modified,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Title => "/Title",
            Self::Author => "/Author",
            Self::Subject => "/Subject",
            Self::Keywords => "/Keywords",
            Self::Creator => "/Creator",
            Self::Producer => "/Producer",
            Self::Created => "/CreationDate",
            Self::Modified => "/ModDate",
        }
    }
}

pub struct MetadataChange<'a> {
    pub field: MetadataField,
    pub value: Option<&'a str>,
}

pub struct PdfMetadata {
    pub fields: [Option<String>; 8],
    pub has_xmp: bool,
}

impl Qpdf {
    pub fn read_metadata(
        &self,
        input: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfMetadata, PdfError> {
        let operation = self.operation(&cancelled)?;
        let (input, _) = operation.inspect_input(input, 1)?;
        let document = operation.document_objects(&input)?;
        let (trailer, _, catalog) = metadata_locations(&document)?;
        let (_, info) = find_info(&document, trailer)?;
        let fields = MetadataField::ALL.map(|field| {
            info.get(field.key())
                .and_then(Value::as_str)
                .and_then(|value| value.strip_prefix("u:"))
                .map(str::to_owned)
        });
        Ok(PdfMetadata {
            fields,
            has_xmp: !catalog["/Metadata"].is_null(),
        })
    }

    pub fn edit_metadata(
        &self,
        input: &Path,
        changes: &[MetadataChange<'_>],
        remove_xmp: bool,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        if (changes.is_empty() && !remove_xmp) || changes.len() > MetadataField::ALL.len() {
            return Err(PdfError::InvalidInput(
                "Update at least one metadata field or remove the embedded metadata",
            ));
        }
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, pages) = operation.prepare_edit(input, &output)?;
        let document = operation.document_objects(&source)?;
        let (trailer, catalog_key, catalog) = metadata_locations(&document)?;
        let (old_info, mut info) = find_info(&document, trailer)?;
        let mut patch = Map::new();
        let mut expected = Map::new();
        for change in changes {
            let key = change.field.key();
            let value = change
                .value
                .filter(|value| !value.is_empty())
                .map(|value| metadata_value(change.field, value))
                .transpose()?;
            expected.insert(
                key.to_owned(),
                value.as_ref().map_or(Value::Null, |value| json!(value)),
            );
            if let Some(value) = value {
                info.insert(key.to_owned(), json!(value));
            } else {
                info.remove(key);
            }
        }
        if !changes.is_empty() {
            let mut trailer = trailer.as_object().ok_or(INVALID_INFO)?.clone();
            if info.is_empty() {
                trailer.remove("/Info");
            } else {
                let reference = match old_info {
                    Some(reference) => reference.to_owned(),
                    None => {
                        let next = document["qpdf"][0]["maxobjectid"]
                            .as_u64()
                            .and_then(|number| number.checked_add(1))
                            .ok_or(INVALID_INFO)?;
                        format!("{next} 0 R")
                    }
                };
                patch.insert(format!("obj:{reference}"), json!({"value": info}));
                trailer.insert("/Info".into(), json!(reference));
            }
            patch.insert("trailer".into(), json!({"value": trailer}));
        }
        if remove_xmp {
            let mut catalog = catalog.as_object().ok_or(INVALID_INFO)?.clone();
            catalog.remove("/Metadata");
            patch.insert(catalog_key, json!({"value": catalog}));
        }

        let directory = output
            .path()
            .parent()
            .expect("staged output has a directory");
        let mut update = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer(
            update.as_file_mut(),
            &json!({"qpdf": [document["qpdf"][0], patch]}),
        )
        .map_err(io::Error::other)?;
        let update = update.into_temp_path();
        let mut argument = OsString::from("--update-from-json=");
        argument.push(qpdf_path(&update)?);
        operation.expect_success([qpdf_path(&source)?, qpdf_path(output.path())?, &argument])?;

        let verified = operation.document_objects(output.path())?;
        let (trailer, _, catalog) = metadata_locations(&verified)?;
        let (_, info) = find_info(&verified, trailer)?;
        if expected
            .iter()
            .any(|(key, value)| info.get(key).unwrap_or(&Value::Null) != value)
            || (remove_xmp && !catalog["/Metadata"].is_null())
        {
            return Err(PdfError::InvalidOutput(
                "The PDF metadata changes could not be verified",
            ));
        }
        operation.publish(output, pages)
    }
}

fn find_info<'a>(
    document: &'a Value,
    trailer: &'a Value,
) -> Result<(Option<&'a str>, Map<String, Value>), PdfError> {
    let info = &trailer["/Info"];
    if info.is_null() {
        return Ok((None, Map::new()));
    }
    if let Some(reference) = info.as_str() {
        let value = &document["qpdf"][1][format!("obj:{reference}")]["value"];
        return Ok((
            Some(reference),
            value.as_object().ok_or(INVALID_INFO)?.clone(),
        ));
    }
    Ok((None, info.as_object().ok_or(INVALID_INFO)?.clone()))
}

fn metadata_value(field: MetadataField, value: &str) -> Result<String, PdfError> {
    if value.len() > 4096
        || value
            .chars()
            .any(|character| character.is_control() && character != '\n')
    {
        return Err(PdfError::InvalidInput(
            "Metadata fields support up to 4 KiB of text without control characters",
        ));
    }
    if !matches!(field, MetadataField::Created | MetadataField::Modified) {
        return Ok(format!("u:{value}"));
    }
    let invalid = || PdfError::InvalidInput("Enter dates as YYYY-MM-DD or YYYY-MM-DDTHH:MM:SSZ");
    let bytes = value.as_bytes();
    if !matches!(bytes.len(), 10 | 20) || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(invalid());
    }
    let parse = |part: &[u8]| -> Result<u32, PdfError> {
        if !part.iter().all(u8::is_ascii_digit) {
            return Err(invalid());
        }
        Ok(part
            .iter()
            .fold(0, |value, digit| value * 10 + u32::from(digit - b'0')))
    };
    let year = parse(&bytes[..4])?;
    let month = parse(&bytes[5..7])?;
    let day = parse(&bytes[8..10])?;
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    if year == 0 || day == 0 || day > days {
        return Err(invalid());
    }
    let date = format!("u:D:{year:04}{month:02}{day:02}");
    if bytes.len() == 10 {
        return Ok(date);
    }
    if bytes[10] != b'T' || bytes[13] != b':' || bytes[16] != b':' || bytes[19] != b'Z' {
        return Err(invalid());
    }
    let hour = parse(&bytes[11..13])?;
    let minute = parse(&bytes[14..16])?;
    let second = parse(&bytes[17..19])?;
    if hour > 23 || minute > 59 || second > 59 {
        return Err(invalid());
    }
    Ok(format!("{date}{hour:02}{minute:02}{second:02}Z"))
}
