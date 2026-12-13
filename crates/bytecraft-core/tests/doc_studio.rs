use bytecraft_core::documents::{DocFormat, convert, inspect};
use std::{env, fs, io::Write, path::Path};

fn package(path: &Path, mimetype: &str, content: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut zip = zip::ZipWriter::new(fs::File::create(path)?);
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("mimetype", options)?;
    zip.write_all(mimetype.as_bytes())?;
    zip.start_file("content.xml", options)?;
    zip.write_all(content.as_bytes())?;
    zip.start_file("META-INF/manifest.xml", options)?;
    write!(
        zip,
        r#"<?xml version="1.0"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2"><manifest:file-entry manifest:full-path="/" manifest:media-type="{mimetype}" manifest:version="1.2"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#
    )?;
    zip.finish()?;
    Ok(())
}

#[test]
fn markdown_and_plain_text_require_no_office_engine() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let md = temp.path().join("source.md");
    fs::write(
        &md,
        "# ByteCraft\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n<script>bad()</script>\n\n![alt](https://example.test/img.png)\n",
    )?;
    let page = temp.path().join("page.html");
    let plain = temp.path().join("page.txt");
    convert(&md, &page, DocFormat::Html, None, None, || false)?;
    convert(&md, &plain, DocFormat::Txt, None, None, || false)?;
    let html = fs::read_to_string(&page)?;
    assert!(html.contains("<h1>ByteCraft</h1>") && html.contains("<table>"));
    assert!(!html.contains("bad()") && !html.contains("example.test"));
    assert!(fs::read_to_string(&plain)?.contains("1\t2"));
    assert!(convert(&md, &page, DocFormat::Html, None, None, || false).is_err());
    let stopped = temp.path().join("stopped.html");
    assert!(convert(&md, &stopped, DocFormat::Html, None, None, || true).is_err());
    assert!(!stopped.exists());
    Ok(())
}

#[test]
#[ignore = "requires installed LibreOffice Writer, Calc, and Impress"]
fn office_routes_and_worksheet_export_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    let office = env::var_os("BYTECRAFT_SOFFICE").ok_or("Set BYTECRAFT_SOFFICE")?;
    let office = Path::new(&office);
    let temp = tempfile::tempdir()?;
    let write = |name: &str, text: &str| -> std::io::Result<_> {
        let path = temp.path().join(name);
        fs::write(&path, text)?;
        Ok(path)
    };
    let export = |source: &Path, name: &str, target, sheet| {
        let out = temp.path().join(name);
        convert(source, &out, target, Some(office), sheet, || false)?;
        Ok::<_, bytecraft_core::pdf::PdfError>(out)
    };
    let md = write("notes.md", "# DOC Studio\n\nRésumé and বাংলা\n")?;
    let docx = export(&md, "notes.docx", DocFormat::Docx, None)?;
    let odt = export(&docx, "notes.odt", DocFormat::Odt, None)?;
    let doc = export(&odt, "notes.doc", DocFormat::Doc, None)?;
    let rtf = export(&doc, "notes.rtf", DocFormat::Rtf, None)?;
    let txt = export(&rtf, "notes.txt", DocFormat::Txt, None)?;
    assert!(fs::read_to_string(txt)?.contains("Résumé"));
    let web = write(
        "source.html",
        "<h1>Web document</h1><script>alert(1)</script><p>Visible text</p>",
    )?;
    let visible = export(&web, "web.txt", DocFormat::Txt, None)?;
    let text = fs::read_to_string(visible)?;
    assert!(text.contains("Visible text") && !text.contains("alert"));

    let ods = temp.path().join("sheets.ods");
    package(
        &ods,
        "application/vnd.oasis.opendocument.spreadsheet",
        r#"<?xml version="1.0"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:body><office:spreadsheet>
<table:table table:name="First"><table:table-row><table:table-cell office:value-type="string"><text:p>FIRST SHEET</text:p></table:table-cell></table:table-row></table:table>
<table:table table:name="Second"><table:table-row><table:table-cell office:value-type="string"><text:p>SECOND SHEET</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>42</text:p></table:table-cell></table:table-row></table:table>
</office:spreadsheet></office:body></office:document-content>"#,
    )?;
    assert_eq!(inspect(&ods)?.sheets, ["First", "Second"]);
    let xlsx = export(&ods, "sheets.xlsx", DocFormat::Xlsx, None)?;
    assert_eq!(inspect(&xlsx)?.sheets, ["First", "Second"]);
    let tsv = export(&xlsx, "second.tsv", DocFormat::Tsv, Some(2))?;
    assert!(fs::read_to_string(&tsv)?.contains("SECOND SHEET\t42"));
    let xls = export(&xlsx, "sheets.xls", DocFormat::Xls, None)?;
    let csv = export(&xls, "first.csv", DocFormat::Csv, Some(1))?;
    assert!(fs::read_to_string(csv)?.contains("FIRST SHEET"));
    let flat = write("flat.csv", "code,expression\n001,=1+1\n")?;
    let flat_xlsx = export(&flat, "flat.xlsx", DocFormat::Xlsx, None)?;
    let flat_back = export(&flat_xlsx, "flat-back.csv", DocFormat::Csv, Some(1))?;
    assert!(fs::read_to_string(flat_back)?.contains("001,=1+1"));

    let odp = temp.path().join("slides.odp");
    package(
        &odp,
        "application/vnd.oasis.opendocument.presentation",
        r#"<?xml version="1.0"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.2"><office:body><office:presentation>
<draw:page draw:name="First"><draw:frame svg:x="1cm" svg:y="1cm" svg:width="12cm" svg:height="3cm"><draw:text-box><text:p>ByteCraft slide</text:p></draw:text-box></draw:frame></draw:page>
</office:presentation></office:body></office:document-content>"#,
    )?;
    let pptx = export(&odp, "slides.pptx", DocFormat::Pptx, None)?;
    {
        use std::io::Read;
        let mut zip = zip::ZipArchive::new(fs::File::open(&pptx)?)?;
        let mut slide = String::new();
        zip.by_name("ppt/slides/slide1.xml")?
            .read_to_string(&mut slide)?;
        assert!(slide.contains("ByteCraft slide"));
    }
    let ppt = export(&pptx, "slides.ppt", DocFormat::Ppt, None)?;
    export(&ppt, "slides-out.odp", DocFormat::Odp, None)?;
    assert!(fs::read_to_string(&md)?.starts_with("# DOC Studio"));
    Ok(())
}
