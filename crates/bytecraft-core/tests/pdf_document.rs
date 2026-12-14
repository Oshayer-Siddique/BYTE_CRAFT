use bytecraft_core::pdf::{DocumentPaper, DocumentRenderer, PdfError, Qpdf};
use serde_json::Value;
use std::{env, fs, path::Path, process::Command, time::Duration};

#[test]
#[ignore = "requires QPDF, Chromium, Poppler, and the desktop Mermaid bundle"]
fn paginates_wide_documents_and_keeps_the_source() -> Result<(), Box<dyn std::error::Error>> {
    let qpdf = env::var_os("BYTECRAFT_QPDF").expect("BYTECRAFT_QPDF");
    let chrome = env::var_os("BYTECRAFT_CHROMIUM").expect("BYTECRAFT_CHROMIUM");
    let poppler = env::var_os("BYTECRAFT_POPPLER").expect("BYTECRAFT_POPPLER");
    let pdftotext = Path::new(&poppler).join(format!("pdftotext{}", env::consts::EXE_SUFFIX));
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
    assert!(sizes.iter().all(|size| *size == sizes[0]), "{sizes:?}");
    assert!((sizes[0].0 - 595.3).abs() < 2.0 && (sizes[0].1 - 841.9).abs() < 2.0);
    let text = Command::new(&pdftotext)
        .args(["-layout"])
        .arg(&md_pdf)
        .arg("-")
        .output()?;
    assert!(text.status.success());
    let text = String::from_utf8(text.stdout)?;
    for word in [
        "SummaryPortrait",
        "Column14 Header:",
        "Row01Col01",
        "Row85Col14",
        "Step01",
        "Step11",
        "FinalPortrait",
    ] {
        assert!(text.contains(word), "Missing PDF text {word}");
    }
    let long = dir.join("long.md");
    let long_pdf = dir.join("long.pdf");
    let paragraphs = (1..=125)
        .map(|line| format!("<p>OversizeLine{line:03}</p>"))
        .collect::<String>();
    fs::write(
        &long,
        format!(
            "<table><thead><tr><th>Details</th></tr></thead><tbody><tr><td>{paragraphs}</td></tr></tbody></table>"
        ),
    )?;
    render(&long, &long_pdf, DocumentPaper::Letter)?;
    let long_text = Command::new(&pdftotext)
        .arg("-layout")
        .arg(&long_pdf)
        .arg("-")
        .output()?;
    assert!(long_text.status.success());
    let long_text = String::from_utf8(long_text.stdout)?;
    let occupied_pages: Vec<_> = long_text
        .split('\x0c')
        .filter(|page| page.contains("OversizeLine"))
        .collect();
    assert!(occupied_pages.len() > 1);
    assert!(
        occupied_pages.iter().all(|page| page.contains("Row 1")),
        "{long_text}"
    );
    for line in 1..=125 {
        assert_eq!(
            long_text.matches(&format!("OversizeLine{line:03}")).count(),
            1
        );
    }
    let vertical = dir.join("vertical.md");
    let vertical_pdf = dir.join("vertical.pdf");
    fs::write(
        &vertical,
        "# Vertical chart\n\n```mermaid\nflowchart LR\n  A[FirstStage detailed chart label] --> B[SecondStage detailed chart label] --> C[ThirdStage detailed chart label] --> D[FourthStage detailed chart label] --> E[FifthStage detailed chart label]\n```\n",
    )?;
    render(&vertical, &vertical_pdf, DocumentPaper::Letter)?;
    assert!(
        page_sizes(Path::new(&qpdf), &vertical_pdf)?
            .iter()
            .all(|size| *size == (612., 792.))
    );
    let bbox = Command::new(&pdftotext)
        .arg("-bbox")
        .arg(&vertical_pdf)
        .arg("-")
        .output()?;
    assert!(bbox.status.success());
    let bbox = String::from_utf8(bbox.stdout)?;
    let tree = roxmltree::Document::parse_with_options(
        &bbox,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )?;
    let position = |word| -> Result<(f64, f64), Box<dyn std::error::Error>> {
        let node = tree
            .descendants()
            .find(|node| node.has_tag_name("word") && node.text() == Some(word))
            .ok_or_else(|| format!("missing chart label {word}: {bbox}"))?;
        Ok((
            node.attribute("xMin").ok_or("missing x")?.parse()?,
            node.attribute("yMin").ok_or("missing y")?.parse()?,
        ))
    };
    let first = position("FirstStage")?;
    let last = position("FifthStage")?;
    assert!(
        (first.0 - last.0).abs() < 25.0 && last.1 - first.1 > 100.0,
        "{first:?} {last:?}"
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
            ("vertical.pdf", vertical_pdf),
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
