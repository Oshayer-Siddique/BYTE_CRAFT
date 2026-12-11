use bytecraft_core::pdf::{PdfError, Qpdf};
use std::{
    env, fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const WRITER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
 xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
 xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
 xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
 xmlns:xlink="http://www.w3.org/1999/xlink"
 office:version="1.2" office:mimetype="application/vnd.oasis.opendocument.text">
 <office:body><office:text><text:p>Writer conversion marker</text:p>EXTERNAL_IMAGE</office:text></office:body>
</office:document>"#;

const CALC: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
 xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
 xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
 office:version="1.2" office:mimetype="application/vnd.oasis.opendocument.spreadsheet">
 <office:body><office:spreadsheet><table:table table:name="Sheet1">
 <table:table-row><table:table-cell office:value-type="string"><text:p>Calc conversion marker</text:p>
 </table:table-cell></table:table-row></table:table></office:spreadsheet></office:body>
</office:document>"#;

const IMPRESS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
 xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
 xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
 xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
 xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
 office:version="1.2" office:mimetype="application/vnd.oasis.opendocument.presentation">
 <office:automatic-styles><style:page-layout style:name="pl1"><style:page-layout-properties
 xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
 fo:page-width="28cm" fo:page-height="21cm"/></style:page-layout></office:automatic-styles>
 <office:master-styles><style:master-page style:name="Default" style:page-layout-name="pl1"/></office:master-styles>
 <office:body><office:presentation><draw:page draw:name="Slide1" draw:master-page-name="Default">
 <draw:frame svg:x="2cm" svg:y="2cm" svg:width="20cm" svg:height="4cm">
 <draw:text-box><text:p>Impress conversion marker</text:p></draw:text-box>
 </draw:frame></draw:page></office:presentation></office:body>
</office:document>"#;

#[test]
#[ignore = "requires QPDF, Poppler and LibreOffice"]
fn converts_office_formats_and_keeps_the_originals() -> Result<(), Box<dyn std::error::Error>> {
    let qpdf = PathBuf::from(env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF"));
    let soffice = PathBuf::from(env::var_os("BYTECRAFT_SOFFICE").expect("BYTECRAFT_SOFFICE"));
    let poppler = PathBuf::from(env::var_os("BYTECRAFT_POPPLER").expect("BYTECRAFT_POPPLER"));
    let extractor = poppler.join(format!("pdftotext{}", env::consts::EXE_SUFFIX));
    let engine = Qpdf::new(&qpdf, Duration::from_secs(40))?;
    let work = tempfile::tempdir()?;
    let directory = work.path();

    for (extension, xml, formats, marker) in [
        (
            "fodt",
            WRITER,
            ["doc", "docx", "odt"],
            "Writer conversion marker",
        ),
        (
            "fods",
            CALC,
            ["xls", "xlsx", "ods"],
            "Calc conversion marker",
        ),
        (
            "fodp",
            IMPRESS,
            ["ppt", "pptx", "odp"],
            "Impress conversion marker",
        ),
    ] {
        let flat = directory.join(format!("source.{extension}"));
        fs::write(&flat, xml.replace("EXTERNAL_IMAGE", ""))?;
        for format in formats {
            let source = fixture(&soffice, directory, &flat, format)?;
            let original = fs::read(&source)?;
            let pdf = directory.join(format!("converted-{format}.pdf"));
            let result = engine.office_to_pdf(&source, &soffice, &pdf, || false)?;
            assert!(result.pages > 0, "{format}");
            let text = directory.join(format!("readback-{format}.txt"));
            engine.export_text(&pdf, false, &extractor, &text, || false)?;
            let data = fs::read_to_string(text)?;
            assert!(data.contains(marker), "{format}: {data}");
            assert_eq!(fs::read(source)?, original, "{format}");
        }
    }

    let invalid = directory.join("invalid.docx");
    fs::write(&invalid, "not a package")?;
    let rejected = directory.join("rejected.pdf");
    assert!(matches!(
        engine.office_to_pdf(&invalid, &soffice, &rejected, || false),
        Err(PdfError::InvalidInput(_))
    ));
    assert!(!rejected.exists());
    Ok(())
}

#[test]
#[ignore = "requires QPDF and LibreOffice"]
fn converts_office_without_fetching_an_external_image() -> Result<(), Box<dyn std::error::Error>> {
    let qpdf = PathBuf::from(env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF"));
    let soffice = PathBuf::from(env::var_os("BYTECRAFT_SOFFICE").expect("BYTECRAFT_SOFFICE"));
    let engine = Qpdf::new(&qpdf, Duration::from_secs(40))?;
    let work = tempfile::tempdir()?;
    let directory = work.path();
    // Creating the fixture only saves a linked image. The server below is
    // bound afterwards so every connection would be from ByteCraft's job.
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    drop(listener);
    let link = format!(
        r#"<text:p><draw:frame svg:width="2cm" svg:height="2cm">
        <draw:image xlink:href="http://{address}/image.png" xlink:type="simple"
          xlink:show="embed" xlink:actuate="onLoad"/>
        </draw:frame></text:p>"#
    );
    let flat = directory.join("source.fodt");
    fs::write(&flat, WRITER.replace("EXTERNAL_IMAGE", &link))?;
    let source = fixture(&soffice, directory, &flat, "odt")?;
    let listener = TcpListener::bind(address)?;
    listener.set_nonblocking(true)?;
    engine.office_to_pdf(&source, &soffice, &directory.join("converted.pdf"), || {
        false
    })?;
    assert!(
        matches!(listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
    Ok(())
}

fn fixture(
    soffice: &Path,
    directory: &Path,
    source: &Path,
    extension: &str,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let profile = tempfile::tempdir()?;
    let uri = url::Url::from_directory_path(profile.path())
        .map_err(|()| "invalid fixture profile path")?;
    let output = Command::new(soffice)
        .arg(format!("-env:UserInstallation={uri}"))
        .args(["--headless", "--convert-to", extension, "--outdir"])
        .arg(directory)
        .arg(source)
        .output()?;
    let file = directory.join("source").with_extension(extension);
    assert!(
        output.status.success() && file.is_file(),
        "{extension}: {} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(file)
}
