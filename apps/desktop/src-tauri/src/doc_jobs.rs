use super::{
    Interaction, PdfJobs, SavedOutput, configured_qpdf, document_bundle, find_document_browser,
    lock_error, office_program,
};
use bytecraft_core::{
    documents::{self, DocFormat, DocResult, DocSource},
    pdf::{DocumentPaper, DocumentRenderer},
};
use serde::Deserialize;
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
pub struct DocJobs {
    source: Mutex<Option<PathBuf>>,
    active: Mutex<Option<Arc<AtomicBool>>>,
}

#[derive(Deserialize)]
pub struct DocRequest {
    target: DocFormat,
    sheet: Option<u16>,
    letter: bool,
}

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[tauri::command]
pub fn doc_office_available() -> bool {
    office_program().is_ok()
}

#[tauri::command]
pub async fn select_doc_source(app: AppHandle, dropped: bool) -> Result<Option<DocSource>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let source = if dropped {
            match workspace
                .dropped
                .lock()
                .map_err(lock_error)?
                .take()
                .transpose()?
            {
                Some(mut paths) if paths.len() == 1 => paths.pop(),
                Some(_) => return Err("Choose one document at a time.".into()),
                None => None,
            }
        } else {
            app.dialog()
                .file()
                .set_title("Open in DOC Studio")
                .add_filter("Documents and spreadsheets", documents::EXTENSIONS)
                .blocking_pick_file()
                .map(|file| file.into_path().map_err(message))
                .transpose()?
        };
        let Some(source) = source else {
            return Ok(None);
        };
        let info = documents::inspect(&source).map_err(message)?;
        *app.state::<DocJobs>().source.lock().map_err(lock_error)? = Some(source);
        Ok(Some(info))
    })
    .await
    .map_err(message)?
}

#[tauri::command]
pub async fn run_doc_job(app: AppHandle, request: DocRequest) -> Result<Option<DocResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = app.state::<PdfJobs>();
        let _interaction = Interaction::acquire(&workspace.interaction)?;
        let state = app.state::<DocJobs>();
        let source = state
            .source
            .lock()
            .map_err(lock_error)?
            .clone()
            .ok_or("Open a document first.")?;
        let format = documents::inspect(&source).map_err(message)?.format;
        let target = request.target;
        let pdf_text = target == DocFormat::Pdf
            && matches!(format, DocFormat::Html | DocFormat::Md | DocFormat::Txt);
        let pdf_office = target == DocFormat::Pdf && !pdf_text;
        let office = if pdf_office
            || (target != DocFormat::Pdf && documents::needs_office(format, target))
        {
            Some(office_program()?)
        } else {
            None
        };
        let extension = target.extension();
        let stem = source.file_stem().unwrap_or_default().to_string_lossy();
        let Some(destination) = app
            .dialog()
            .file()
            .set_title("Save DOC Studio output")
            .set_directory(source.parent().unwrap_or(&source))
            .set_file_name(format!("{stem}-converted.{extension}"))
            .add_filter(extension.to_ascii_uppercase(), &[extension])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let mut destination = destination.into_path().map_err(message)?;
        if destination.extension().is_none() {
            destination.set_extension(extension);
        }
        if !destination
            .extension()
            .and_then(|value| value.to_str())
            .is_some_and(|value| value.eq_ignore_ascii_case(extension))
        {
            return Err(format!("Save the output with the .{extension} extension."));
        }
        let token = Arc::new(AtomicBool::new(false));
        *state.active.lock().map_err(lock_error)? = Some(token.clone());
        let cancelled = || token.load(Ordering::Relaxed);
        let _ = app.emit("doc-job-stage", "Converting and checking the saved file");
        let result = (|| {
            if target == DocFormat::Pdf {
                let engine = configured_qpdf()?;
                let result = if pdf_text {
                    let executable = find_document_browser()?;
                    let mermaid = document_bundle(&app);
                    engine.document_to_pdf(
                        &source,
                        if request.letter {
                            DocumentPaper::Letter
                        } else {
                            DocumentPaper::A4
                        },
                        DocumentRenderer {
                            executable: &executable,
                            mermaid: mermaid.as_deref(),
                        },
                        &destination,
                        cancelled,
                    )
                } else {
                    engine.office_to_pdf(
                        &source,
                        office.as_deref().ok_or("LibreOffice is unavailable.")?,
                        &destination,
                        cancelled,
                    )
                }
                .map_err(message)?;
                Ok(DocResult {
                    path: result.path,
                    bytes: result.output_bytes,
                })
            } else {
                documents::convert(
                    &source,
                    &destination,
                    target,
                    office.as_deref(),
                    request.sheet,
                    cancelled,
                )
                .map_err(message)
            }
        })();
        *state.active.lock().map_err(lock_error)? = None;
        let result = result?;
        *workspace.last_output.lock().map_err(lock_error)? = Some(SavedOutput {
            path: result.path.clone(),
            extension: Some(extension),
        });
        Ok(Some(result))
    })
    .await
    .map_err(message)?
}

#[tauri::command]
pub fn cancel_doc_job(state: State<'_, DocJobs>) -> Result<bool, String> {
    if let Some(token) = state.active.lock().map_err(lock_error)?.as_ref() {
        token.store(true, Ordering::Relaxed);
        Ok(true)
    } else {
        Ok(false)
    }
}
