use bytecraft_core::pdf::{DocumentPaper, DocumentRenderer, PdfError, Qpdf};
use serde_json::Value;
use std::{env, fs, path::Path, process::Command, time::Duration};

#[test]
#[ignore = "requires QPDF, Chromium, and the desktop Mermaid bundle"]
fn paginates_wide_documents_and_keeps_the_source() -> Result<(), Box<dyn std::error::Error>> {
    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF");
    let chrome = env::var_os("BYTECRAFT_CHROMIUM").expect("BYTECRAFT_CHROMIUM");
    let bundle = env::var_os("BYTECRAFT_MERMAID").expect("BYTECRAFT_MERMAID");
    let mermaid = fs::read_to_string(bundle)?;
    let work = tempfile::tempdir()?;
    let dir = work.path();
    let engine = Qpdf::new(Path::new(&qpdf), Duration::from_secs(45))?;
    let render = |source: &Path, output: &Path, paper| {
        engine.document_to_pdf(
            source,
            paper,
            DocumentRenderer {
                executable: Path::new(&chrome),
                mermaid: Some(&mermaid),
            },
            output,
            || false,
        )
    };

    let columns = 14;
    let mut markdown = String::from("# SummaryPortrait\n\nShort introductory paragraph.\n\n");
    for col in 1..=columns {
        markdown.push_str(&format!("| Column{col:02} Header"));
    }
    markdown.push_str("|\n");
    for _ in 0..columns {
        markdown.push_str("|---");
    }
    markdown.push_str("|\n");
    for row in 1..=85 {
        for col in 1..=columns {
            markdown.push_str(&format!("| Row{row:02}Col{col:02}"));
        }
        markdown.push_str("|\n");
    }
    markdown.push_str("\n```mermaid\nflowchart LR\n");
    for n in 1..=10 {
        markdown.push_str(&format!("  Step{n:02} --> Step{:02}\n", n + 1));
    }
    markdown.push_str("```\n\nFinalPortrait\n");
    let md = dir.join("wide.md");
    let md_pdf = dir.join("wide.pdf");
    fs::write(&md, &markdown)?;
    let result = render(&md, &md_pdf, DocumentPaper::A4)?;
    assert!(result.pages >= 5);
    let sizes = page_sizes(Path::new(&qpdf), &md_pdf)?;
    let preview = engine.preview_document(
        &md,
        DocumentPaper::A4,
        DocumentRenderer {
            executable: Path::new(&chrome),
            mermaid: Some(&mermaid),
        },
        || false,
    )?;
    let inspected_preview = dir.join("preview-copy.pdf");
    fs::write(&inspected_preview, preview)?;
    assert_eq!(page_sizes(Path::new(&qpdf), &inspected_preview)?, sizes);
    assert!(sizes[0].0 < sizes[0].1, "{sizes:?}");
    assert!(
        sizes.last().unwrap().0 < sizes.last().unwrap().1,
        "{sizes:?}"
    );
    assert!(
        sizes
            .iter()
            .filter(|(width, height)| width > height)
            .count()
            >= 3,
        "{sizes:?}"
    );
    assert_eq!(fs::read_to_string(&md)?, markdown);

    let html = dir.join("chart.html");
    let html_pdf = dir.join("chart.pdf");
    fs::write(
        dir.join("local.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="900" height="100"><rect width="900" height="100" fill="blue"/></svg>"#,
    )?;
    fs::write(
        &html,
        r##"<!doctype html><html><head><style>p {color: blue}</style></head>
      <body><p>HtmlPortrait</p><div style="width: 340px; height: 160px; overflow: auto"><figure>
        <svg viewBox="0 0 1280 350" width="1280" height="350" onload="document.write('HandlerRan')">
          <rect x="0" y="0" width="1280" height="350" fill="#ddd"/>
          <text x="20" y="40">SvgChartLeft</text><text x="1160" y="325">SvgChartRight</text>
        </svg><figcaption>ChartCaption</figcaption>
      </figure><img src="local.svg" alt="LocalGraphic"></div><img src="https://127.0.0.1:9/probe.png" alt="RemoteGraphic">
      <script>document.write('ScriptRan')</script></body></html>"##,
    )?;
    render(&html, &html_pdf, DocumentPaper::Letter)?;
    let sizes = page_sizes(Path::new(&qpdf), &html_pdf)?;
    assert_eq!(sizes[0], (612., 792.));
    assert!(sizes.iter().any(|(width, _)| *width > 1000.), "{sizes:?}");

    let txt = dir.join("plain.txt");
    let txt_pdf = dir.join("plain.pdf");
    fs::write(
        &txt,
        format!(
            "Plain start <literal> & end\n{} FinalText\n",
            "abcdefgh ".repeat(150)
        ),
    )?;
    render(&txt, &txt_pdf, DocumentPaper::Letter)?;
    assert_eq!(page_sizes(Path::new(&qpdf), &txt_pdf)?, [(612., 792.)]);
    assert!(render(&txt, &md_pdf, DocumentPaper::A4).is_err());

    let cancelled = engine.document_to_pdf(
        &md,
        DocumentPaper::A4,
        DocumentRenderer {
            executable: Path::new(&chrome),
            mermaid: Some(&mermaid),
        },
        &dir.join("cancelled.pdf"),
        || true,
    );
    assert!(matches!(cancelled, Err(PdfError::Cancelled)));
    assert!(!dir.join("cancelled.pdf").exists());

    if let Some(retain) = env::var_os("BYTECRAFT_DOCUMENT_TEST_OUTPUT") {
        let retain = Path::new(&retain);
        fs::create_dir_all(retain)?;
        for (name, path) in [
            ("wide.pdf", md_pdf),
            ("chart.pdf", html_pdf),
            ("plain.pdf", txt_pdf),
        ] {
            fs::copy(path, retain.join(name))?;
        }
    }
    Ok(())
}

fn page_sizes(qpdf: &Path, pdf: &Path) -> Result<Vec<(f64, f64)>, Box<dyn std::error::Error>> {
    let result = Command::new(qpdf).arg("--json").arg(pdf).output()?;
    assert!(result.status.success());
    let json: Value = serde_json::from_slice(&result.stdout)?;
    let mut sizes = Vec::new();
    for page in json["pages"].as_array().ok_or("no PDF pages")? {
        let reference = page["object"].as_str().ok_or("missing page reference")?;
        let media = &json["qpdf"][1][format!("obj:{reference}")]["value"]["/MediaBox"];
        sizes.push((
            media[2].as_f64().ok_or("missing PDF page width")?,
            media[3].as_f64().ok_or("missing PDF page height")?,
        ));
    }
    Ok(sizes)
}
