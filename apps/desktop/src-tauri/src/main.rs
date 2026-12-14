#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engines;
mod pdf_jobs;
mod workflow;
mod workflow_history;

#[tauri::command]
fn app_version() -> &'static str {
    bytecraft_core::version()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(pdf_jobs::PdfJobs::default())
        .manage(pdf_jobs::doc_jobs::DocJobs::default())
        .manage(pdf_jobs::audio_jobs::AudioJobs::default())
        .manage(workflow::Workflow::default())
        .manage(workflow_history::History::default())
        .manage(pdf_jobs::video_jobs::VideoJobs::default())
        .manage(pdf_jobs::data_jobs::DataJobs::default())
        .manage(pdf_jobs::archive_jobs::ArchiveJobs::default())
        .on_window_event(pdf_jobs::file_drop)
        .invoke_handler(tauri::generate_handler![
            app_version,
            pdf_jobs::doc_jobs::doc_office_available,
            pdf_jobs::doc_jobs::select_doc_source,
            pdf_jobs::doc_jobs::run_doc_job,
            pdf_jobs::doc_jobs::cancel_doc_job,
            pdf_jobs::audio_jobs::select_audio_files,
            pdf_jobs::audio_jobs::select_audio_cover,
            pdf_jobs::audio_jobs::preview_audio_clip,
            pdf_jobs::audio_jobs::inspect_audio_waveform,
            pdf_jobs::audio_jobs::detect_audio_silence,
            pdf_jobs::audio_jobs::compare_audio_clip,
            pdf_jobs::audio_jobs::run_audio_job,
            pdf_jobs::audio_jobs::cancel_audio_job,
            workflow::pick_workflow_inputs,
            workflow::pick_workflow_destination,
            workflow::use_workflow_source_folder,
            workflow::run_workflow_file,
            workflow::cancel_workflow_file,
            workflow::inspect_workflow_file,
            workflow_history::recent_workflow_jobs,
            workflow_history::clear_workflow_history,
            workflow_history::open_workflow_output_folder,
            pdf_jobs::video_jobs::video_source,
            pdf_jobs::video_jobs::select_video_source,
            pdf_jobs::video_jobs::select_video_clips,
            pdf_jobs::video_jobs::run_video_job,
            pdf_jobs::video_jobs::video_compression_advice,
            pdf_jobs::video_jobs::preview_video_frame,
            pdf_jobs::video_jobs::preview_video_segment,
            pdf_jobs::video_jobs::video_trim_keyframes,
            pdf_jobs::video_jobs::sample_video_compression,
            pdf_jobs::video_jobs::cancel_video_job,
            pdf_jobs::data_jobs::select_data_source,
            pdf_jobs::data_jobs::data_source,
            pdf_jobs::data_jobs::clear_data_source,
            pdf_jobs::data_jobs::run_data_checksum,
            pdf_jobs::data_jobs::run_data_table,
            pdf_jobs::data_jobs::run_data_structured,
            pdf_jobs::data_jobs::cancel_data_job,
            pdf_jobs::archive_jobs::select_archive_sources,
            pdf_jobs::archive_jobs::remove_archive_sources,
            pdf_jobs::archive_jobs::use_saved_archive,
            pdf_jobs::archive_jobs::archive_sources,
            pdf_jobs::archive_jobs::run_archive_create,
            pdf_jobs::archive_jobs::run_archive_extract,
            pdf_jobs::archive_jobs::run_archive_batch,
            pdf_jobs::archive_jobs::run_archive_inspect,
            pdf_jobs::archive_jobs::run_archive_preview,
            pdf_jobs::archive_jobs::select_zip_additions,
            pdf_jobs::archive_jobs::remove_zip_additions,
            pdf_jobs::archive_jobs::run_zip_edit,
            pdf_jobs::archive_jobs::cancel_archive_create,
            pdf_jobs::image_jobs::pick_studio_image,
            pdf_jobs::image_jobs::preview_studio_image,
            pdf_jobs::image_jobs::read_image_metadata,
            pdf_jobs::image_jobs::run_studio_image,
            pdf_jobs::image_jobs::cancel_studio_image,
            pdf_jobs::image_jobs::image_is_running,
            pdf_jobs::image_jobs::select_saved_image,
            pdf_jobs::pick_pdfs,
            pdf_jobs::pick_images,
            pdf_jobs::pick_document,
            pdf_jobs::pick_office,
            pdf_jobs::take_pdf_drop,
            pdf_jobs::clear_pdf_selection,
            pdf_jobs::select_saved_pdf,
            pdf_jobs::open_pdf_output,
            pdf_jobs::open_pdf_preview,
            pdf_jobs::read_pdf_preview,
            pdf_jobs::close_pdf_preview,
            pdf_jobs::preview_document_pdf,
            pdf_jobs::cancel_document_preview,
            pdf_jobs::run_pdf,
            pdf_jobs::read_pdf_metadata,
            pdf_jobs::read_pdf_form,
            pdf_jobs::cancel_pdf,
            pdf_jobs::pdf_is_running,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start ByteCraft");
}
