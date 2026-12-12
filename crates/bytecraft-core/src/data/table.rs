use super::{
    Conversion, MAX_INPUT, MAX_OUTPUT, OutputBuffer, ensure_running, invalid, publish, read_text,
    value::json,
};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::{io, path::Path};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TableFormat {
    Csv,
    Tsv,
    Json,
}

impl TableFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Json => "json",
        }
    }
    fn delimiter(self, value: Option<char>) -> io::Result<u8> {
        let value = value.unwrap_or(if self == Self::Tsv { '\t' } else { ',' });
        if value == '\t' || value.is_ascii() && !value.is_ascii_control() {
            Ok(value as u8)
        } else {
            Err(invalid("Choose a printable ASCII delimiter or Tab."))
        }
    }
}

pub struct TableOptions {
    pub header: bool,
    pub input_delimiter: Option<char>,
    pub output_delimiter: Option<char>,
    pub quote: char,
}

struct Table {
    headers: Option<Vec<String>>,
    rows: Vec<Vec<String>>,
}

fn validate_headers(headers: &[String]) -> io::Result<()> {
    let mut unique = HashSet::new();
    if headers
        .iter()
        .any(|header| header.trim().is_empty() || !unique.insert(header))
    {
        return Err(invalid(
            "Column names must be nonempty and unique for conversion to JSON.",
        ));
    }
    Ok(())
}

fn read_delimited(
    text: &str,
    delimiter: u8,
    quote: u8,
    header: bool,
    cancelled: &impl Fn() -> bool,
) -> io::Result<Table> {
    if delimiter == quote {
        return Err(invalid("Delimiter and quote must be different."));
    }
    validate_quoting(text.as_bytes(), delimiter, quote, cancelled)?;
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .quote(quote)
        .has_headers(false)
        .from_reader(text.as_bytes());
    let mut table = Table {
        headers: None,
        rows: Vec::new(),
    };
    let mut cells = 0;
    for (index, row) in reader.records().enumerate() {
        ensure_running(cancelled)?;
        let row = row.map_err(|error| invalid(error.to_string()))?;
        cells += row.len();
        if row.len() > 256 || index >= 100_000 + usize::from(header) || cells > 1_000_000 {
            return Err(invalid(
                "Use at most 100,000 data rows, 256 columns, and 1 million cells.",
            ));
        }
        let row = row.iter().map(str::to_owned).collect();
        if index == 0 && header {
            table.headers = Some(row);
        } else {
            table.rows.push(row);
        }
    }
    Ok(table)
}

fn validate_quoting(
    data: &[u8],
    delimiter: u8,
    quote: u8,
    cancelled: &impl Fn() -> bool,
) -> io::Result<()> {
    #[derive(Clone, Copy)]
    enum Field {
        Start,
        Bare,
        Quoted,
        Closed,
    }
    use Field::*;
    let mut field = Start;
    for (index, byte) in data.iter().copied().enumerate() {
        if index.is_multiple_of(65536) {
            ensure_running(cancelled)?;
        }
        field = match (
            field,
            byte == quote,
            byte == delimiter || matches!(byte, b'\r' | b'\n'),
        ) {
            (Quoted, true, _) => Closed,
            (Quoted, false, _) => Quoted,
            (Closed, true, _) => Quoted,
            (_, false, true) => Start,
            (Start, true, _) => Quoted,
            (Bare, true, _) | (Closed, false, false) => {
                return Err(invalid(format!("Invalid quoting near byte {}.", index + 1)));
            }
            _ => Bare,
        };
    }
    if matches!(field, Quoted) {
        return Err(invalid("A quoted field did not close."));
    }
    Ok(())
}

fn cell(value: Value) -> io::Result<String> {
    Ok(match value {
        Value::String(value) => value,
        Value::Null => String::new(),
        Value::Number(value) => value.to_string(),
        Value::Bool(value) => value.to_string(),
        _ => {
            return Err(invalid(
                "Table cells must be strings, numbers, booleans, or null.",
            ));
        }
    })
}

fn read_json_table(text: &str, header: bool, cancelled: &impl Fn() -> bool) -> io::Result<Table> {
    let Value::Array(rows) = json(text)? else {
        return Err(invalid("Use an array of JSON records or rows."));
    };
    if rows.len() > 100_000 {
        return Err(invalid("Use up to 100,000 data rows."));
    }
    let mut table = Table {
        headers: None,
        rows: Vec::new(),
    };
    let mut cells = 0;
    for row in rows {
        ensure_running(cancelled)?;
        let row = match row {
            Value::Object(mut row) => {
                if !header {
                    return Err(invalid(
                        "Enable column headers for an array of JSON objects.",
                    ));
                }
                let headers = table
                    .headers
                    .get_or_insert_with(|| row.keys().cloned().collect());
                if headers.is_empty()
                    || row.len() != headers.len()
                    || !headers.iter().all(|key| row.contains_key(key))
                {
                    return Err(invalid(
                        "Every JSON record must have the same named columns.",
                    ));
                }
                headers
                    .iter()
                    .map(|key| cell(row.remove(key).expect("column exists")))
                    .collect::<io::Result<Vec<_>>>()?
            }
            Value::Array(values) if !header => values
                .into_iter()
                .map(cell)
                .collect::<io::Result<Vec<_>>>()?,
            _ => {
                return Err(invalid(
                    "With headers enabled, use JSON objects. For JSON arrays of cells, turn headers off.",
                ));
            }
        };
        cells += row.len();
        if row.is_empty()
            || row.len() > 256
            || cells > 1_000_000
            || table
                .rows
                .first()
                .is_some_and(|first| first.len() != row.len())
        {
            return Err(invalid(
                "Use equal-length rows with 1 to 256 columns and up to 1 million cells.",
            ));
        }
        table.rows.push(row);
    }
    if let Some(headers) = &table.headers {
        validate_headers(headers)?;
    }
    Ok(table)
}

pub fn convert_table(
    source: &Path,
    destination: &Path,
    from: TableFormat,
    to: TableFormat,
    options: TableOptions,
    cancelled: impl Fn() -> bool,
) -> io::Result<Conversion> {
    if from == TableFormat::Json && to == TableFormat::Json {
        return Err(invalid("Choose CSV or TSV as the output for JSON tables."));
    }
    if !matches!(options.quote, '"' | '\'') {
        return Err(invalid("Choose a double or single quote character."));
    }
    let quote = options.quote as u8;
    let input = read_text(source, MAX_INPUT, &cancelled)?;
    let table = if from == TableFormat::Json {
        read_json_table(&input, options.header, &cancelled)?
    } else {
        read_delimited(
            &input,
            from.delimiter(options.input_delimiter)?,
            quote,
            options.header,
            &cancelled,
        )?
    };
    if to == TableFormat::Json {
        let note = if table.rows.is_empty() && table.headers.is_some() {
            Some("The table had headers only. The JSON output is an empty array.")
        } else if from != TableFormat::Json {
            Some("CSV and TSV cells are exported as JSON strings.")
        } else {
            None
        };
        let rows = if let Some(headers) = table.headers {
            validate_headers(&headers)?;
            let header_bytes = headers.iter().map(String::len).sum::<usize>() as u64;
            if header_bytes * table.rows.len() as u64 > MAX_OUTPUT {
                return Err(invalid(
                    "Repeated JSON field names would exceed the output limit.",
                ));
            }
            table
                .rows
                .into_iter()
                .map(|row| {
                    Value::Object(
                        headers
                            .iter()
                            .cloned()
                            .zip(row.into_iter().map(Value::String))
                            .collect::<Map<_, _>>(),
                    )
                })
                .collect()
        } else {
            table
                .rows
                .into_iter()
                .map(|row| Value::Array(row.into_iter().map(Value::String).collect()))
                .collect()
        };
        let expected = Value::Array(rows);
        let mut output = OutputBuffer::default();
        serde_json::to_writer_pretty(&mut output, &expected)?;
        return publish(
            destination,
            to.extension(),
            &output.0,
            note,
            |written| {
                if json(written)? != expected {
                    return Err(invalid("The saved JSON did not pass verification."));
                }
                Ok(())
            },
            &cancelled,
        );
    }
    let delimiter = to.delimiter(options.output_delimiter)?;
    if delimiter == quote {
        return Err(invalid("Delimiter and quote must be different."));
    }
    let mut writer = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .quote(quote)
        .from_writer(OutputBuffer::default());
    if let Some(headers) = &table.headers {
        writer.write_record(headers)?;
    }
    for row in &table.rows {
        ensure_running(&cancelled)?;
        writer.write_record(row)?;
    }
    let output = writer.into_inner().map_err(|error| error.into_error())?;
    let note = (from == TableFormat::Json)
        .then_some("CSV and TSV store scalar values as text. JSON null becomes an empty field.");
    publish(
        destination,
        to.extension(),
        &output.0,
        note,
        |written| {
            let verified = read_delimited(written, delimiter, quote, options.header, &cancelled)?;
            if verified.rows != table.rows || verified.headers != table.headers {
                return Err(invalid("The saved table did not pass verification."));
            }
            Ok(())
        },
        &cancelled,
    )
}
