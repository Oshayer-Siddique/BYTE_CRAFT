use bytecraft_core::pdf::Qpdf;
use std::{path::PathBuf, time::Duration};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let usage =
        "usage: pdf_merge <qpdf executable> <new output.pdf> <input1.pdf> <input2.pdf> [...]";
    let executable = args.next().ok_or(usage)?;
    let destination = args.next().ok_or(usage)?;
    let inputs: Vec<_> = args.collect();
    let qpdf = Qpdf::new(&executable, Duration::from_secs(120))?;
    let pdf = qpdf.merge(&inputs, &destination, || false)?;
    println!("Merged {} pages into {}", pdf.pages, pdf.path.display());
    Ok(())
}
