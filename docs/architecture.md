# ByteCraft architecture proposal

Use a Cargo workspace with a UI-independent Rust core, format detection and tool registry, job execution and resource control, and format-specific engines. Group closely related modules initially and split crates where independent testing or packaging benefits. The desktop entry point lives under `apps/desktop` with `frontend` and `src-tauri`. Cross-engine fixtures live under `tests/fixtures`.

The Next.js static export uses TypeScript, Tailwind CSS, shadcn/ui, and Zustand where local client state merits it. Tauri 2 supplies the desktop webview, file dialogs, and the typed bridge. The frontend requests detection, compatible tools, submission, progress, cancellation and result retrieval through explicit commands. Development servers are for development only.

The Rust application layer owns a registry of stable tool IDs, format contracts, capabilities, and typed options. The job scheduler bounds CPU, memory and subprocess use. A submitted request passes format, capability and output-path checks before entering the queue. Jobs progress through queued, running and terminal states. Cancellation terminates the subprocess tree and releases resources. Results carry structured errors, warnings, and verified file metadata.

Each external engine sits behind a typed adapter. Probe version and features before offering a route. Use QPDF for candidate PDF structural operations, PDFium for candidate authoritative rendering, and evaluate PDF.js for the interactive UI preview. Integrate FFmpeg, LibreOffice, Pandoc, and archive and image engines behind separate capability checks. See the [dependency matrix](dependencies.md).

Write each candidate to a job-owned staging path on the destination filesystem when practical. Validate it, then publish with an explicit collision policy and an atomic filesystem operation suited to the platform. Separate job state from UI state and keep history optional and local. The first end-to-end slice should take one supported PDF from selection through processing, validation, and opening the result.
