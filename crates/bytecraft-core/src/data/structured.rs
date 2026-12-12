use super::{
    Conversion, MAX_INPUT, MAX_OUTPUT, OutputBuffer, ensure_running, invalid, publish, read_text,
    value::{StrictValue, json},
};
use serde_json::{Map, Number, Value};
use std::io::{self, Write};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StructuredFormat {
    Json,
    Yaml,
    Toml,
    Xml,
}

impl StructuredFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Yaml => "yaml",
            Self::Toml => "toml",
            Self::Xml => "xml",
        }
    }
}

fn read_toml(value: toml::Value, dates: &mut bool) -> io::Result<Value> {
    Ok(match value {
        toml::Value::String(text) => Value::String(text),
        toml::Value::Integer(number) => number.into(),
        toml::Value::Float(number) => {
            Value::Number(Number::from_f64(number).ok_or_else(|| {
                invalid("The destination does not support non-finite TOML numbers.")
            })?)
        }
        toml::Value::Boolean(value) => Value::Bool(value),
        toml::Value::Datetime(value) => {
            *dates = true;
            Value::String(value.to_string())
        }
        toml::Value::Array(values) => Value::Array(
            values
                .into_iter()
                .map(|value| read_toml(value, dates))
                .collect::<io::Result<_>>()?,
        ),
        toml::Value::Table(values) => Value::Object(
            values
                .into_iter()
                .map(|(key, value)| Ok((key, read_toml(value, dates)?)))
                .collect::<io::Result<_>>()?,
        ),
    })
}

fn read(format: StructuredFormat, text: &str) -> io::Result<(Value, bool)> {
    let mut dates = false;
    let value = match format {
        StructuredFormat::Json => json(text)?,
        StructuredFormat::Yaml => {
            let options = serde_saphyr::options! {
                duplicate_keys: serde_saphyr::DuplicateKeyPolicy::Error,
                reject_unsupported_tags: true,
                budget: serde_saphyr::budget! {
                    max_depth: 64,
                    max_nodes: 500_000,
                    max_aliases: 0,
                    max_total_scalar_bytes: MAX_OUTPUT as usize,
                },
            };
            serde_saphyr::from_str_with_options::<StrictValue>(text, options)
                .map_err(|error| invalid(format!("YAML: {error}")))?
                .0
        }
        StructuredFormat::Toml => {
            let parsed = text
                .parse::<toml::Table>()
                .map_err(|error| invalid(format!("TOML: {error}")))?;
            read_toml(toml::Value::Table(parsed), &mut dates)?
        }
        StructuredFormat::Xml => {
            let parsed = roxmltree::Document::parse_with_options(
                text,
                roxmltree::ParsingOptions {
                    allow_dtd: false,
                    nodes_limit: 500_000,
                    ..Default::default()
                },
            )
            .map_err(|error| invalid(format!("XML: {error}")))?;
            xml_tree(parsed.root_element(), 0)?
        }
    };
    Ok((value, dates))
}

fn xml_node(name: &str, attributes: Map<String, Value>, children: Vec<Value>) -> Value {
    let mut object = Map::new();
    object.insert("name".into(), Value::String(name.into()));
    object.insert("attributes".into(), Value::Object(attributes));
    object.insert("children".into(), Value::Array(children));
    Value::Object(object)
}

fn xml_tree(node: roxmltree::Node<'_, '_>, depth: usize) -> io::Result<Value> {
    if depth > 64
        || node.tag_name().namespace().is_some()
        || node.attributes().any(|attr| attr.namespace().is_some())
    {
        return Err(invalid(
            "XML conversion supports elements without namespaces, up to 64 levels deep.",
        ));
    }
    let attributes = node
        .attributes()
        .map(|attr| (attr.name().into(), Value::String(attr.value().into())))
        .collect();
    let mut children = Vec::new();
    for child in node.children() {
        if child.is_element() {
            children.push(xml_tree(child, depth + 1)?);
        } else if let Some(text) = child.text().filter(|_| child.is_text()) {
            if let Some(Value::String(previous)) = children.last_mut() {
                previous.push_str(text);
            } else {
                children.push(Value::String(text.into()));
            }
        }
    }
    Ok(xml_node(node.tag_name().name(), attributes, children))
}

fn plain_xml_tree(name: &str, value: &Value, depth: usize) -> io::Result<Value> {
    if depth > 64 {
        return Err(invalid("XML output supports up to 64 levels of nesting."));
    }
    let children = match value {
        Value::Object(fields) => fields
            .iter()
            .map(|(key, value)| plain_xml_tree(key, value, depth + 1))
            .collect::<io::Result<Vec<_>>>()?,
        Value::Array(items) => items
            .iter()
            .map(|value| plain_xml_tree("item", value, depth + 1))
            .collect::<io::Result<Vec<_>>>()?,
        Value::String(text) if !text.is_empty() => vec![Value::String(text.clone())],
        Value::Number(value) => vec![Value::String(value.to_string())],
        Value::Bool(value) => vec![Value::String(value.to_string())],
        _ => Vec::new(),
    };
    Ok(xml_node(name, Map::new(), children))
}

fn xml_name(name: &str) -> io::Result<&str> {
    let mut characters = name.bytes();
    if !characters
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        || characters.any(|c| !c.is_ascii_alphanumeric() && !matches!(c, b'_' | b'-' | b'.'))
    {
        return Err(invalid(format!(
            "{name:?} cannot be used as an XML name. Use letters, numbers, underscores, hyphens, or periods, starting with a letter or underscore."
        )));
    }
    Ok(name)
}

fn escape_xml(mut text: &str, attribute: bool, output: &mut OutputBuffer) -> io::Result<()> {
    while let Some(index) = text.find(|c| {
        matches!(c, '&' | '<' | '>' | '\r') || attribute && matches!(c, '"' | '\t' | '\n')
    }) {
        let (plain, rest) = text.split_at(index);
        output.write_all(plain.as_bytes())?;
        let entity = match rest.as_bytes()[0] {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            b'\r' => "&#13;",
            b'\t' => "&#9;",
            b'\n' => "&#10;",
            _ => unreachable!(),
        };
        output.write_all(entity.as_bytes())?;
        text = &rest[1..];
    }
    output.write_all(text.as_bytes())
}

fn write_xml(
    node: &Value,
    output: &mut OutputBuffer,
    depth: usize,
    cancelled: &impl Fn() -> bool,
) -> io::Result<()> {
    ensure_running(cancelled)?;
    if depth > 64 {
        return Err(invalid("XML output supports up to 64 levels of nesting."));
    }
    let object = node
        .as_object()
        .filter(|map| map.len() == 3)
        .ok_or_else(|| invalid("XML elements require name, attributes, and children."))?;
    let name = xml_name(
        object
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("An XML element must have a text name."))?,
    )?;
    let attributes = object
        .get("attributes")
        .and_then(Value::as_object)
        .ok_or_else(|| invalid("XML attributes must be an object with text values."))?;
    let children = object
        .get("children")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("XML children must be an array of element objects and text."))?;
    write!(output, "<{name}")?;
    for (key, value) in attributes {
        let key = xml_name(key)?;
        if key == "xmlns" {
            return Err(invalid("XML namespaces are unsupported."));
        }
        let text = value
            .as_str()
            .ok_or_else(|| invalid("XML attributes must be text."))?;
        write!(output, " {key}=\"")?;
        escape_xml(text, true, output)?;
        output.write_all(b"\"")?;
    }
    if children.is_empty() {
        return output.write_all(b"/>");
    }
    output.write_all(b">")?;
    for child in children {
        if let Some(text) = child.as_str() {
            escape_xml(text, false, output)?;
        } else {
            write_xml(child, output, depth + 1, cancelled)?;
        }
    }
    write!(output, "</{name}>")
}

pub fn convert_structured(
    source: &Path,
    destination: &Path,
    from: StructuredFormat,
    to: StructuredFormat,
    cancelled: impl Fn() -> bool,
) -> io::Result<Conversion> {
    if from == to {
        return Err(invalid("Choose a different output format."));
    }
    let input = read_text(source, MAX_INPUT, &cancelled)?;
    let (mut value, dates) = read(from, &input)?;
    ensure_running(&cancelled)?;
    let mut note = if from == StructuredFormat::Xml {
        Some(
            "XML became an ordered tree of names, attributes, and children. Comments and processing instructions are omitted.",
        )
    } else if dates {
        Some("TOML dates and times become text in the converted file.")
    } else {
        None
    };
    let mut output = OutputBuffer::default();
    match to {
        StructuredFormat::Json => serde_json::to_writer_pretty(&mut output, &value)?,
        StructuredFormat::Yaml => {
            let yaml = serde_saphyr::to_string(&value)
                .map_err(|error| invalid(format!("YAML output: {error}")))?;
            output.write_all(yaml.as_bytes())?;
        }
        StructuredFormat::Toml => {
            if !value.is_object() {
                return Err(invalid("TOML requires a top-level object."));
            }
            let toml = toml::to_string_pretty(&value)
                .map_err(|error| invalid(format!("TOML cannot represent this input: {error}")))?;
            output.write_all(toml.as_bytes())?;
        }
        StructuredFormat::Xml => {
            if !value.as_object().is_some_and(|map| {
                ["name", "attributes", "children"]
                    .iter()
                    .all(|key| map.contains_key(*key))
            }) {
                value = plain_xml_tree("data", &value, 0)?;
                note = Some(
                    "XML uses elements and text. Scalar types become text, arrays use item elements, and null becomes an empty element.",
                );
            }
            output.write_all(b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n")?;
            write_xml(&value, &mut output, 0, &cancelled)?;
        }
    }
    output.write_all(b"\n")?;
    publish(
        destination,
        to.extension(),
        &output.0,
        note,
        |written| {
            if read(to, written)?.0 != value {
                return Err(invalid(
                    "The destination format would change the data. No file was saved.",
                ));
            }
            Ok(())
        },
        &cancelled,
    )
}
