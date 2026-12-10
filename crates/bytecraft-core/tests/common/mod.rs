use std::io::Write;
use std::path::Path;

pub fn write_pdf(path: &Path, label: &str) -> std::io::Result<()> {
    write_pdf_with_signature_marker(path, label, false)
}

pub fn write_pdf_with_signature_marker(
    path: &Path,
    label: &str,
    signed: bool,
) -> std::io::Result<()> {
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let stream = format!("BT /F1 16 Tf 40 140 Td ({label}) Tj ET\n");
    let mut objects = vec![
        if signed {
            "<< /Type /Catalog /Pages 2 0 R /Perms << /DocMDP 6 0 R >> >>".to_owned()
        } else {
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned()
        },
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    if signed {
        objects.push("<< /Type /Sig /ByteRange [0 1 2 3] /Contents <00> >>".to_owned());
    }
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        write!(pdf, "{} 0 obj\n{object}\nendobj\n", index + 1)?;
    }
    let xref = pdf.len();
    write!(pdf, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1)?;
    for offset in offsets {
        writeln!(pdf, "{offset:010} 00000 n ")?;
    }
    write!(
        pdf,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    )?;
    std::fs::write(path, pdf)
}
