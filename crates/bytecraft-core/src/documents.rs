use crate::{
    output::StagedOutput,
    pdf::{
        PdfError,
        office::{office_command, run_office},
        qpdf_path,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, BufReader, Read, Seek, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use zip::{ZipArchive, read::Config, unstable::read::ZipIterable};

const MAX_SOURCE: u64 = 64 * 1024 * 1024;
const MAX_OUTPUT: u64 = 128 * 1024 * 1024;
const MAX_TEXT: u64 = 4 * 1024 * 1024;
const OLE: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
pub const EXTENSIONS: &[&str] = &[
    "doc", "docx", "odt", "rtf", "txt", "html", "htm", "xls", "xlsx", "ods", "csv", "tsv", "md",
    "markdown", "ppt", "pptx", "odp",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DocFormat {
    Doc,
    Docx,
    Odt,
    Rtf,
    Txt,
    Html,
    Xls,
    Xlsx,
    Ods,
    Csv,
    Tsv,
    Ppt,
    Pptx,
    Odp,
    Md,
    Pdf,
}

impl DocFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Doc => "doc",
            Self::Docx => "docx",
            Self::Odt => "odt",
            Self::Rtf => "rtf",
            Self::Txt => "txt",
            Self::Html => "html",
            Self::Odp => "odp",
            Self::Md => "md",
            Self::Pdf => "pdf",
            Self::Pptx => "pptx",
            Self::Ppt => "ppt",
            Self::Tsv => "tsv",
            Self::Csv => "csv",
            Self::Ods => "ods",
            Self::Xlsx => "xlsx",
            Self::Xls => "xls",
        }
    }

    fn from_path(path: &Path) -> Result<Self, PdfError> {
        Ok(
            match path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str()
            {
                "doc" => Self::Doc,
                "docx" => Self::Docx,
                "odt" => Self::Odt,
                "rtf" => Self::Rtf,
                "txt" => Self::Txt,
                "html" | "htm" => Self::Html,
                "odp" => Self::Odp,
                "md" | "markdown" => Self::Md,
                "pptx" => Self::Pptx,
                "ppt" => Self::Ppt,
                "tsv" => Self::Tsv,
                "csv" => Self::Csv,
                "ods" => Self::Ods,
                "xlsx" => Self::Xlsx,
                "xls" => Self::Xls,
                _ => {
                    return Err(PdfError::InvalidInput(
                        "Choose a supported DOC Studio file.",
                    ));
                }
            },
        )
    }

    pub fn spreadsheet(self) -> bool {
        matches!(
            self,
            Self::Xls | Self::Xlsx | Self::Ods | Self::Csv | Self::Tsv
        )
    }

    pub fn presentation(self) -> bool {
        matches!(self, Self::Ppt | Self::Pptx | Self::Odp)
    }

    fn flat(self) -> bool {
        matches!(self, Self::Csv | Self::Tsv)
    }

    fn delimiter(self) -> u8 {
        if self == Self::Tsv { b'\t' } else { b',' }
    }

    fn filter(self) -> &'static str {
        match self {
            Self::Doc => "doc:MS Word 97",
            Self::Docx => "docx:Office Open XML Text",
            Self::Odt => "odt:writer8",
            Self::Rtf => "rtf:Rich Text Format",
            Self::Txt => "txt:Text (encoded):UTF8",
            Self::Html => "html:HTML (StarWriter)",
            Self::Xls => "xls:MS Excel 97",
            Self::Xlsx => "xlsx:Calc MS Excel 2007 XML",
            Self::Ods => "ods:calc8",
            Self::Ppt => "ppt:MS PowerPoint 97",
            Self::Pptx => "pptx:Impress MS PowerPoint 2007 XML",
            Self::Odp => "odp:impress8",
            Self::Md | Self::Pdf => unreachable!("not a LibreOffice target"),
            Self::Csv | Self::Tsv => "csv:Text - txt - csv (StarCalc)",
        }
    }
}

#[derive(Serialize)]
pub struct DocSource {
    pub name: String,
    pub format: DocFormat,
    pub bytes: u64,
    pub preview: Option<String>,
    pub sheets: Vec<String>,
}

#[derive(Serialize)]
pub struct DocResult {
    pub path: PathBuf,
    pub bytes: u64,
}

fn invalid(message: &'static str) -> PdfError {
    PdfError::InvalidInput(message)
}
fn zip_error(error: impl std::fmt::Display) -> PdfError {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string()).into()
}

fn package(path: &Path) -> Result<ZipArchive<BufReader<File>>, PdfError> {
    let mut file = BufReader::new(File::open(path)?);
    let directory = ZipIterable::try_new(&mut file, Config::default()).map_err(zip_error)?;
    if directory.len() > 4096 {
        return Err(invalid("Office packages may contain up to 4,096 parts."));
    }
    file.rewind()?;
    let mut archive = ZipArchive::new(file).map_err(zip_error)?;
    if archive.has_duplicate_names() || archive.has_overlapping_entries().map_err(zip_error)? {
        return Err(invalid(
            "The Office package has duplicate or overlapping parts.",
        ));
    }
    let mut expanded = 0_u64;
    for index in 0..archive.len() {
        let part = archive.by_index_raw(index).map_err(zip_error)?;
        expanded = expanded.saturating_add(part.size());
        if expanded > 256 * 1024 * 1024 || part.encrypted() {
            return Err(invalid(
                "This Office package is encrypted or exceeds the expansion limit.",
            ));
        }
    }
    Ok(archive)
}

fn read_part(
    archive: &mut ZipArchive<BufReader<File>>,
    name: &str,
    limit: u64,
) -> Result<String, PdfError> {
    let part = archive.by_name(name).map_err(zip_error)?;
    let mut text = String::new();
    part.take(limit + 1).read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        return Err(invalid("An Office metadata part exceeds the size limit."));
    }
    Ok(text)
}

fn text_file(path: &Path, limit: u64) -> Result<String, PdfError> {
    let mut text = String::new();
    File::open(path)?
        .take(limit + 1)
        .read_to_string(&mut text)
        .map_err(|error| {
            if error.kind() == io::ErrorKind::InvalidData {
                invalid("Choose a UTF-8 text file.")
            } else {
                error.into()
            }
        })?;
    if text.len() as u64 > limit || text.contains('\0') {
        return Err(invalid("Choose a UTF-8 text file within the size limit."));
    }
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}

fn check_format(path: &Path, format: DocFormat, limit: u64) -> Result<u64, PdfError> {
    let metadata = path.symlink_metadata()?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > limit {
        return Err(invalid(
            "Choose a non-empty regular file within the size limit.",
        ));
    }
    match format {
        DocFormat::Doc | DocFormat::Xls | DocFormat::Ppt => {
            let mut magic = [0; 8];
            File::open(path)?.read_exact(&mut magic)?;
            if magic != OLE {
                return Err(invalid(
                    "The file does not have a legacy Office document signature.",
                ));
            }
        }
        DocFormat::Docx
        | DocFormat::Odt
        | DocFormat::Xlsx
        | DocFormat::Ods
        | DocFormat::Pptx
        | DocFormat::Odp => {
            let mut archive = package(path)?;
            match format {
                DocFormat::Docx => {
                    archive.by_name("word/document.xml").map_err(zip_error)?;
                }
                DocFormat::Pptx => {
                    archive.by_name("ppt/presentation.xml").map_err(zip_error)?;
                }
                DocFormat::Xlsx => {
                    archive.by_name("xl/workbook.xml").map_err(zip_error)?;
                }
                _ => {
                    let expected = match format {
                        DocFormat::Ods => "application/vnd.oasis.opendocument.spreadsheet",
                        DocFormat::Odp => "application/vnd.oasis.opendocument.presentation",
                        _ => "application/vnd.oasis.opendocument.text",
                    };
                    if read_part(&mut archive, "mimetype", 200)? != expected {
                        return Err(invalid(
                            "The file contents do not match the selected OpenDocument format.",
                        ));
                    }
                }
            }
        }
        DocFormat::Rtf => {
            let mut magic = [0; 5];
            File::open(path)?.read_exact(&mut magic)?;
            if &magic != br"{\rtf" {
                return Err(invalid("The file does not have an RTF header."));
            }
        }
        DocFormat::Txt | DocFormat::Html | DocFormat::Csv | DocFormat::Tsv | DocFormat::Md => {
            text_file(path, MAX_TEXT)?;
        }
        DocFormat::Pdf => return Err(invalid("Use the PDF export route.")),
    }
    Ok(metadata.len())
}

fn safe_html(input: &str) -> String {
    let body = ammonia::Builder::default()
        .rm_tags(&[
            "a", "img", "video", "audio", "source", "iframe", "svg", "math",
        ])
        .url_schemes(std::collections::HashSet::new())
        .clean(input);
    format!("<!doctype html><html><head><meta charset=\"utf-8\"></head><body>{body}</body></html>")
}

pub fn inspect(source: &Path) -> Result<DocSource, PdfError> {
    let format = DocFormat::from_path(source)?;
    let bytes = check_format(source, format, MAX_SOURCE)?;
    let preview = if matches!(
        format,
        DocFormat::Txt | DocFormat::Md | DocFormat::Html | DocFormat::Csv | DocFormat::Tsv
    ) {
        Some(text_file(source, MAX_TEXT)?.chars().take(1400).collect())
    } else {
        None
    };
    Ok(DocSource {
        name: source
            .file_name()
            .ok_or_else(|| invalid("Choose a named document."))?
            .to_string_lossy()
            .into_owned(),
        format,
        bytes,
        preview,
        sheets: sheet_names(source, format)?,
    })
}

fn sheet_names(source: &Path, format: DocFormat) -> Result<Vec<String>, PdfError> {
    let (part, element, parent, namespace) = match format {
        DocFormat::Xlsx => ("xl/workbook.xml", "sheet", "sheets", None),
        DocFormat::Ods => (
            "content.xml",
            "table",
            "spreadsheet",
            Some("urn:oasis:names:tc:opendocument:xmlns:table:1.0"),
        ),
        _ => return Ok(Vec::new()),
    };
    let text = read_part(&mut package(source)?, part, 16 * 1024 * 1024)?;
    let doc = roxmltree::Document::parse(&text).map_err(zip_error)?;
    let sheets: Vec<_> = doc
        .descendants()
        .filter(|node| {
            node.has_tag_name(element)
                && node.parent().is_some_and(|node| node.has_tag_name(parent))
        })
        .filter_map(|node| match namespace {
            Some(ns) => node.attribute((ns, "name")),
            None => node.attribute("name"),
        })
        .take(257)
        .map(str::to_owned)
        .collect();
    if sheets.is_empty() || sheets.len() > 256 {
        return Err(invalid(
            "This workbook must have between 1 and 256 worksheets.",
        ));
    }
    Ok(sheets)
}

fn flat_columns(path: &Path, format: DocFormat) -> Result<usize, PdfError> {
    let text = text_file(path, MAX_TEXT)?;
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(format.delimiter())
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut columns = 0;
    for row in reader.records() {
        columns = columns.max(row.map_err(zip_error)?.len());
        if columns > 256 {
            return Err(invalid("Delimited input supports up to 256 columns."));
        }
    }
    if columns == 0 {
        return Err(invalid("The delimited input is empty."));
    }
    Ok(columns)
}

fn check(deadline: Instant, cancelled: &impl Fn() -> bool) -> Result<(), PdfError> {
    if cancelled() {
        Err(PdfError::Cancelled)
    } else if Instant::now() >= deadline {
        Err(PdfError::Timeout)
    } else {
        Ok(())
    }
}

fn snapshot(
    source: &Path,
    target: &Path,
    deadline: Instant,
    cancelled: &impl Fn() -> bool,
) -> Result<(), PdfError> {
    let metadata = source.symlink_metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_SOURCE {
        return Err(invalid("Choose a regular source up to 64 MiB."));
    }
    let mut input = File::open(source)?;
    let mut output = File::create(target)?;
    let mut block = [0; 64 * 1024];
    let mut total = 0_u64;
    loop {
        check(deadline, cancelled)?;
        let read = input.read(&mut block)?;
        if read == 0 {
            return Ok(());
        }
        total += read as u64;
        if total > MAX_SOURCE {
            return Err(invalid("The source exceeds 64 MiB."));
        }
        output.write_all(&block[..read])?;
    }
}

fn markdown_parser(source: &str) -> pulldown_cmark::Parser<'_> {
    use pulldown_cmark::{Options, Parser};
    Parser::new_ext(
        source,
        Options::ENABLE_TABLES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_FOOTNOTES,
    )
}

fn markdown_html(source: &str) -> String {
    let mut body = String::new();
    pulldown_cmark::html::push_html(&mut body, markdown_parser(source));
    safe_html(&body)
}

fn markdown_text(source: &str) -> String {
    use pulldown_cmark::{Event, TagEnd};
    let mut result = String::new();
    for event in markdown_parser(source) {
        match event {
            Event::Text(text) | Event::Code(text) => result.push_str(&text),
            Event::SoftBreak
            | Event::HardBreak
            | Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::CodeBlock
                | TagEnd::TableRow
                | TagEnd::TableHead,
            ) => result.push('\n'),
            Event::End(TagEnd::TableCell) => result.push('\t'),
            Event::TaskListMarker(done) => result.push_str(if done { "[x] " } else { "[ ] " }),
            _ => {}
        }
    }
    result.trim_end().to_owned() + "\n"
}

pub fn needs_office(source: DocFormat, target: DocFormat) -> bool {
    !matches!(
        (source, target),
        (DocFormat::Md, DocFormat::Html | DocFormat::Txt) | (DocFormat::Txt, DocFormat::Html)
    )
}

pub fn convert(
    source: &Path,
    destination: &Path,
    target: DocFormat,
    soffice: Option<&Path>,
    sheet: Option<u16>,
    cancelled: impl Fn() -> bool,
) -> Result<DocResult, PdfError> {
    let format = DocFormat::from_path(source)?;
    if format.spreadsheet() != target.spreadsheet()
        || format.presentation() != target.presentation()
    {
        return Err(invalid("Choose an output from the same document family."));
    }
    if matches!(target, DocFormat::Md | DocFormat::Pdf)
        || format == DocFormat::Md
            && !matches!(target, DocFormat::Txt | DocFormat::Html | DocFormat::Docx)
    {
        return Err(invalid("Choose a supported output for this document."));
    }
    if format == target {
        return Err(invalid("Choose a different output format."));
    }
    if !destination
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(target.extension()))
    {
        return Err(invalid(
            "The destination extension must match the chosen format.",
        ));
    }
    let deadline = Instant::now() + Duration::from_secs(120);
    let output = StagedOutput::new(destination)?;
    let directory = tempfile::tempdir_in(output.path().parent().expect("staged output directory"))?;
    let working = directory.path();
    let mut source_copy = working.join(format!("document.{}", format.extension()));
    let exported = working.join("export");
    fs::create_dir(&exported)?;
    snapshot(source, &source_copy, deadline, &cancelled)?;
    check_format(&source_copy, format, MAX_SOURCE)?;
    if !needs_office(format, target) {
        let text = text_file(&source_copy, MAX_TEXT)?;
        let rendered = match (format, target) {
            (DocFormat::Md, DocFormat::Html) => markdown_html(&text),
            (DocFormat::Md, DocFormat::Txt) => markdown_text(&text),
            _ => safe_html(&format!(
                "<pre>{}</pre>",
                text.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
            )),
        };
        fs::write(output.path(), rendered)?;
        let (path, bytes) = output.validate_and_publish(|path| {
            check(deadline, &cancelled)?;
            check_format(path, target, MAX_OUTPUT)
        })?;
        return Ok(DocResult { path, bytes });
    }
    let soffice = soffice.ok_or_else(|| invalid("This conversion requires LibreOffice."))?;
    if format == DocFormat::Md {
        let html = markdown_html(&text_file(&source_copy, MAX_TEXT)?);
        source_copy = working.join("document.html");
        fs::write(&source_copy, html)?;
    }
    if format == DocFormat::Html {
        fs::write(&source_copy, safe_html(&text_file(&source_copy, MAX_TEXT)?))?;
    }
    let mut filter = target.filter().to_owned();
    let mut import = (format == DocFormat::Txt).then(|| "Text (encoded):UTF8".to_owned());
    if format.flat() {
        let columns = flat_columns(&source_copy, format)?;
        let types = (1..=columns)
            .map(|column| format!("{column}/2"))
            .collect::<Vec<_>>()
            .join("/");
        import = Some(format!(
            "Text - txt - csv (StarCalc):{},34,76,1,{types},0,false,false,false,false,false,0,false",
            format.delimiter()
        ));
    }
    if target.flat() {
        let sheet = sheet.unwrap_or(1);
        let names = sheet_names(&source_copy, format)?;
        if sheet == 0
            || sheet > 256
            || (format.flat() && sheet != 1)
            || (!names.is_empty() && usize::from(sheet) > names.len())
        {
            return Err(invalid("Choose a worksheet within the workbook."));
        }
        filter.push_str(&format!(
            ":{},34,76,1,,0,false,true,true,false,false,{sheet}",
            target.delimiter()
        ));
    }
    let candidate = run_conversion(
        soffice,
        working,
        &source_copy,
        &exported,
        &filter,
        if target.flat() {
            "csv"
        } else {
            target.extension()
        },
        import.as_deref(),
        deadline,
        &cancelled,
    )?;
    check_format(&candidate, target, MAX_OUTPUT)?;
    if target == DocFormat::Html {
        fs::write(output.path(), safe_html(&text_file(&candidate, MAX_TEXT)?))?;
    } else {
        fs::copy(candidate, output.path())?;
    }
    let (path, bytes) = output.validate_and_publish(|path| {
        check(deadline, &cancelled)?;
        check_format(path, target, MAX_OUTPUT)
    })?;
    Ok(DocResult { path, bytes })
}

#[allow(clippy::too_many_arguments)]
fn run_conversion(
    soffice: &Path,
    working: &Path,
    source: &Path,
    exported: &Path,
    filter: &str,
    extension: &str,
    import: Option<&str>,
    deadline: Instant,
    cancelled: &impl Fn() -> bool,
) -> Result<PathBuf, PdfError> {
    let mut command = office_command(soffice, working, &working.join("profile"))?;
    if let Some(import) = import {
        command.arg(format!("--infilter={import}"));
    }
    command
        .args(["--convert-to", filter, "--outdir"])
        .arg(qpdf_path(exported)?)
        .arg(qpdf_path(source)?);
    let status = run_office(|| check(deadline, cancelled), &mut command, exported)?;
    if !status.success() {
        return Err(PdfError::ExternalFailed {
            engine: "LibreOffice converter",
            status,
        });
    }
    let mut outputs = fs::read_dir(exported)?
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|found| found.eq_ignore_ascii_case(extension))
        });
    let path = outputs.next().ok_or_else(|| invalid("LibreOffice could not produce this format. Check for password protection or a damaged document."))?.path();
    if outputs.next().is_some() {
        return Err(invalid(
            "LibreOffice returned more than one matching output.",
        ));
    }
    Ok(path)
}
