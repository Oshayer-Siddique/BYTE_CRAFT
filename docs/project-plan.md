# ByteCraft v0.1 project plan

ByteCraft is a local-first desktop application for Windows and Linux. Users drop files into the app, choose a compatible operation, see progress, and save verified output locally. The frozen release scope is 70 tools, including 32 PDF tools. The application runs on the CPU and requires no runtime AI or user account.

## Starting point and decisions

- The master spec is the product authority. This plan and AGENTS.md are the durable project record in Git.
- `main` is the local integration baseline. `BYCR-1` contains environment discovery and architecture planning. Each new feature gets the next unused `BYCR-<number>` branch, one branch per feature. Sprint-day numbers are independent of feature numbers.
- Start implementation after the owner reviews the architecture and dependency proposals. Keep version and redistribution choices provisional until checked against actual binaries.
- Use the configured Git author identity. Set the upstream only when the intended GitHub repository and authentication are available.

## Architecture and setup

See [architecture](architecture.md), [environment report](environment-report.md), and [dependency matrix](dependencies.md). Provision Rust with rustup, keep Node under the existing user-level setup, use npm with a lockfile, and install the verified Tauri Linux build prerequisites. Pin the Rust toolchain, frontend dependencies, and runtime sidecar versions as implementation begins. Set up native Windows and Linux CI alongside the first working desktop shell.

## PDF compression strategy

1. Inspect object and image streams. Track their size, encoding, bit depth, color space, transparency, and reuse. Prioritize streams with the greatest potential savings. Preserve text, vectors, links, annotations, forms, and the existing image resolution in lossless mode.
2. Use QPDF and standard DEFLATE for structure. Evaluate Zopfli for a bounded maximum-lossless preset. Deduplicate byte-identical resources only when their interpretation and dependencies match.
3. Compare the existing stream with format-appropriate candidates. For 1-bit images compare CCITT Group 4 and lossless JBIG2. For flat-color raster assets try reversible predictors plus DEFLATE. For suitable color or grayscale images evaluate lossless JPEG 2000 with exact sample and rendering checks. Preserve existing JPEG streams in the baseline.
4. For Balanced and Strong presets, permit JPEG or JPEG 2000 recompression of selected raster images within the chosen quality and resolution limits. Preserve text and vector objects. Exclude lossy JBIG2 symbol substitution. Keep compatibility limits explicit.
5. For Target Size, first try lossless choices. If the user permits loss, search a bounded set of image quality settings and then permitted resolutions. Encode every candidate from the source. Evaluate actual file sizes because codec settings and size are not strictly monotonic. Return the highest-quality verified result found within the target, or the smallest verified result respecting the quality floor with its size shortfall.
6. Reparse each final candidate, inspect document invariants, and verify changed lossless image samples and representative page rendering. Detect signed PDFs before rewriting and require an explicit choice to produce a copy whose original signature cannot be preserved. Publish only after validation. If no valid candidate saves space, report that result and retain the original.
7. Benchmark structural DEFLATE against Zopfli first. Benchmark image encoders separately on text-heavy documents, repeated assets, bitonal scans, color scans, and already optimized files. Record bytes saved, wall time, peak memory, validation results, and reader compatibility. Use the results to decide which optional encoders ship.

## Desktop experience

The owner prioritized the working desktop interface after BYCR-25. BYCR-26 introduces a PDF Studio with a browsable tool library, selection-aware navigation, and a dedicated editor for each implemented operation. BYCR-27 through BYCR-32 add keyboard tool search, local favorites, native PDF drops, measured results with a saved-file handoff, a zoomable page reader, and device-local appearance preferences. Use the real desktop workflows and native integration tests when extending the studio. This sequence preserves the frozen processing-tool catalog.

The desktop uses one Studio name per tool category. The seven names are PDF Studio, Image Studio, Video Studio, Audio Studio, DOC Studio, Archive Studio, and Data Studio. Use these names in desktop navigation, headings, and documentation as each studio becomes available.

## Document conversion

The owner prioritized HTML, Markdown, and TXT export with readable wide tables and intact charts. BYCR-39 uses an installed Chromium browser for local print layout, sanitized UTF-8 input, and a bundled Mermaid renderer for Markdown. It adjusts page width or orientation where needed, repeats table headers, and keeps charts together. QPDF validates the output before publication. Script-driven HTML charts require a static SVG or image, and remote assets are blocked.

BYCR-122 updates Markdown export and its layout preview to keep every page at the selected portrait size. Moderate tables wrap their text. Wider tables stack each row into labeled fields, and wide Mermaid flowcharts are laid out top to bottom when possible. Graphics fit within the page, with readable Mermaid source below diagrams that need substantial reduction. Windows and Ubuntu regression checks used a 14-column table, verified that the last column remained extractable, and checked portrait dimensions and the vertical positions of a Mermaid flowchart’s labels.

BYCR-123 addresses the cross-platform audit findings within the approved local processing architecture. Markdown PDF records stay together when they fit and repeat the row heading when they span pages. The PDF reader loads the selected file in bounded ranges, measures nearby pages for Fit Width, and limits simultaneous page renders while releasing decoded page resources after drawing. Video comparison uses a faster lossless proxy configuration. Audio offers fast and maximum-effort FLAC with decoded-sample verification, and Data Studio uses the output format in its save filter. CI provisions the required engines, and Windows staging can reduce FFmpeg disk allocation with reversible NTFS compression.

## PDF page placement

The owner approved placing new text, photos, and visible signatures through the page preview. BYCR-41 adds selectable text with font, size, color, and rotation controls. BYCR-42 uses the same placement controls for PNG, JPEG, and WebP images and for visible signatures drawn in the app or loaded from an image file. Placement saves a PDF copy and uses the existing PDF tool IDs. Certificate signing and direct editing of existing text are outside the v0.1 scope.

## PDF export

PDF Studio's conversion group reads files locally. Page raster export uses the installed Poppler Cairo renderer with configurable DPI and page selection. QPDF validates the input and Rust verifies each generated image before the app publishes the full output folder. Poppler also extracts UTF-8 text and embedded raster images. Office conversion uses the installed LibreOffice with a private profile, macros and linked updates disabled, and a verified PDF output.

## PDF finishing, security, and metadata

The owner approved delivery of the remaining seven PDF Studio tools in BYCR-49 through BYCR-55. Watermarks, page numbering, and headers and footers share the Chromium placement engine and target selected pages. QPDF protects copies with AES-256, unlocks with the supplied opening or owner password, and receives credentials through a pipe. The metadata editor reads and updates the PDF information dictionary and can remove the separate XMP record. Each operation validates a new copy before saving.

## PDF Studio expansion

After the 32 v0.1 PDF tools, the owner approved continuous scrolling and six additional capabilities. Keep the existing tool IDs and treat the new tools as a follow-up release.

- Reading view offers single-page and continuous scrolling with synchronized navigation and bounded rendering.
- Searchable PDF uses local English and Bangla OCR and keeps the existing page appearance when adding the text layer.
- Fill & Sign edits existing supported form fields and can place a visible signature.
- Permanent redaction creates a fresh PDF from rendered pages with the selected pixels removed and leaves the original untouched.
- Compare PDFs opens two versions side by side with changed-page and text comparison.
- Batch processing reuses the existing compression, watermarking, and export operations across a file selection.
- Watermark removal works on identifiable, separable watermarks and preserves the page beneath them.

## PDF Studio usability update

The owner approved five improvements for the existing tools. BYCR-64 extends the PDF.js reader with Fit Width, local text search, and a stored page per PDF. BYCR-65 shares the thumbnail, preview, and settings layout for placement tools. BYCR-66 adds affected-page and redaction review plus a disposable preview produced by the document export pipeline. BYCR-67 reports batch progress and exposes actions on verified outputs. BYCR-68 improves keyboard access and precise input. The update uses the existing desktop architecture and dependencies.

## Image Studio

The owner approved starting Image Studio after PDF Studio. The first milestone is conversion, compression, and resize through a shared preview and settings panel. Reuse the existing Tauri file dialogs, local job state, atomic output publication, and pinned Rust image codecs. Start with JPEG, PNG, WebP, BMP, and TIFF. Verify animation, icon, and AVIF routes separately before exposing them.

The owner approved completing the seven remaining Image Studio tools. Use separate feature branches for target size, crop, rotate and flip, watermark, metadata cleaning, SVG, and GIF. Keep image operations in the existing bounded Rust workflow. Reuse the installed Chromium raster renderer for SVG and watermark text, and enable GIF in the pinned image codec for frame encoding and decoding.

The owner approved another Image Studio usability pass. BYCR-106 places compatible tools alongside the selected image, shows the active task as the workspace heading, adds common file size presets, and puts resize dimensions and the calculated output size together. GIF tasks offer a file picker for either a GIF or multiple still frames. This update uses the existing desktop architecture and dependencies.

## Archive Studio

The owner approved starting Archive Studio. BYCR-80 adds Create Archive for ZIP, TAR, and TAR.GZ using streaming Rust libraries. The app accepts up to 4,096 entries and 2 GiB of input, rejects links and duplicate portable paths, and verifies the saved copy before publication. BYCR-81 through BYCR-84 add extraction, conversion, AES-256 protection, and inspection under the existing 70-tool catalog. Creation and conversion support ZIP, 7Z, TAR, TAR.GZ, TAR.BZ2, TAR.XZ, and TAR.ZST. Extraction and inspection also accept standalone GZIP, BZIP2, XZ, and Zstandard streams. Password protection encrypts ZIP and 7Z contents while leaving entry names visible. RAR awaits a verified backend and dependency review.

BYCR-85 organizes Archive Studio around the five tasks. File selections for packing and for opening an archive remain available when switching tasks. Users can remove an individual input, send a saved archive into Inspector, and filter the entry list by path.

The owner approved previews for supported text and image entries, batch extraction, and ZIP editing. BYCR-86 previews entries from Inspector. BYCR-87 extracts up to 32 archives with per-file results. BYCR-88 lets users add, remove, and rename entries in unencrypted ZIP archives by saving a new copy. These extend the existing Archive Studio tools.

## Data Studio

The owner approved starting Data Studio. BYCR-89 calculates and verifies streaming file checksums. BYCR-90 converts UTF-8 CSV, TSV, and compatible JSON tables. BYCR-91 converts JSON, YAML, TOML, and XML. The structured converter accepts a compatible subset, rejects duplicate keys and unsafe XML document types, and explains how dates, XML trees, and scalar values map between formats.

## Video Studio

The owner approved starting with Maximum Lossless and Target Size, followed by format conversion. Use local FFmpeg and FFprobe through a typed Rust adapter. BYCR-92 compares stream copy and FFV1 v3 in MKV, checks decoded frame hashes and audio packet hashes, and keeps the original when there is no smaller verified copy. The first preset handles one SDR video track and up to eight compatible audio tracks. Chapter, subtitle, HDR, and display metadata preservation need separate verification before enabling those sources. Benchmark x265 lossless on raw captures, screen recordings, and already compressed footage before adding it to the comparison.

An initial CPU comparison used two-second, 320×240 synthetic clips with matching decoded pixel hashes. FFV1 and x265 lossless produced 268,729 and 245,305 bytes on motion, and 37,906 and 5,281 bytes on a static clip. On a 69,109-byte H.264 MP4, lossless re-encoding grew to 582,409 bytes with FFV1 and 419,551 bytes with x265. Remuxing took 68,781 bytes. These short samples justify keeping stream copy in the comparison and testing x265 on longer real footage before enabling it.

BYCR-93 adds packet verified H.264 padding removal for compatible MP4 recordings and optional H.264 or HEVC re-encoding with quality, bitrate, resolution, frame rate, and audio controls. BYCR-94 budgets audio and container overhead before two-pass encoding. It retries within a fixed budget and reports the achieved size. BYCR-95 adds MP4, MKV, MOV, WebM, and AVI conversion, with an explicit choice between compatible stream copy and re-encoding.

BYCR-96 adds accurate trimming and fast copy for supported keyframe boundaries. BYCR-97 joins ordered clips. Its re-encode mode matches resolution, frame rate, and audio settings, and its stream copy mode requires compatible tracks and timestamps. BYCR-98 exports an individual audio track as M4A, MP3, WAV, FLAC, or Opus. BYCR-99 creates short GIFs with a generated palette. BYCR-100 saves a PNG frame, thumbnail, or up to 60 periodic stills. BYCR-101 brings the eight workflows into one desktop workspace with file drop, per-tool settings, timestamp previews, progress, cancellation, and output handoff.

BYCR-102 estimates track sizes from local stream metadata and samples H.264 padding before recommending a compression route. BYCR-103 encodes a short comparison with the chosen export settings, lets both pictures play against one clock, and extrapolates the measured sample size. BYCR-104 supplies a scrubber, editable trim handles, and keyframe snapping using bounded on-demand WebM playback segments. BYCR-105 reports FFmpeg step progress and gives a per-step time estimate when the processing speed is available. Each step and retry is labeled separately. Linux playback uses WebKitGTK and its GStreamer WebM codecs. The Ubuntu runtime used for preview checks includes the GStreamer base, good, and GL packages.

The first set of editing and encoding routes operates on SDR video and limits program tracks. It rejects unsupported track structures rather than discarding them. The desktop uses compatible FFmpeg and FFprobe binaries from PATH or the configured engine paths.

## Audio Studio

The owner approved the seven Audio Studio tools. BYCR-111 reuses the installed FFmpeg and FFprobe binaries and the typed Rust processing boundary. The workspace offers local playback and a waveform for bounded 12-second mono previews, source format and duration, and settings and output actions for each task.

- Convert between the supported MP3, WAV, FLAC, AAC, M4A, Ogg Vorbis, Opus, and AIFF routes. Compression exposes bitrate, sample rate and channels, and retains the original when no smaller verified result is available.
- Trim to an explicit range with accurate WAV output or MP3 packet copy. Merge two to eight ordered clips after conversion to 48 kHz stereo.
- Normalize using FFmpeg loudnorm with an integrated loudness target and a −1.5 dB true peak target. Change speed from 0.5× to 2× using atempo to preserve pitch. Both save WAV copies.
- Edit common tags and keep, replace, or remove cover art for supported MP3, M4A, and FLAC files. Verify the audio packet hash after editing. Exports use staged outputs with cancellation, format and duration verification, and collision protection.

Real audio integration checks exercised all seven tools and eight export formats on Windows and Ubuntu. Native desktop checks loaded a waveform preview and exported an accurate 1.50-second WAV trim, confirmed by FFprobe, with the original preserved. Windows also verified playback and checked the layout at 390 pixels.

The owner approved five Audio Studio improvements. BYCR-112 compares FLAC settings and checks the SHA-256 hash of decoded integer samples, sample rate, and channel count before saving a smaller copy. BYCR-113 encodes an eight-second comparison using the selected compression settings and offers synchronized switching between stereo playback samples. BYCR-114 adds a zoomable full-file peak overview, scrubber, trim handles, and loop playback. BYCR-115 adds fades and reviewable detection of leading and trailing silence. BYCR-116 adds the verified FLAC, WAV, MP3, and Opus routes to Jobs and stores audio bitrate in named batch presets.

Real audio engine checks passed on Windows and Ubuntu. Native Windows checks exercised the waveform, A/B playback handoff, silence and fade export, FLAC decoded sample equality, and a saved preset applied to a two-file MP3 batch. Native Ubuntu checks exercised the waveform, silence and fade export, and FLAC decoded sample equality with the source preserved.

## DOC Studio

The owner approved the name DOC Studio and the five document conversion tools. BYCR-117 shares the isolated LibreOffice runner from PDF Studio and adds Word conversion. BYCR-118 adds workbook conversion and worksheet selection for CSV and TSV exports. Delimited imports use explicit UTF-8 and text columns. BYCR-119 adds presentation conversion. BYCR-120 adds Markdown to HTML, plain text, and DOCX using the existing Markdown parser and Writer. BYCR-121 integrates the studio workflow, HTML and plain text conversion, and supported PDF routes through the existing PDF engine. The frozen tool IDs remain in the document namespace.

Real LibreOffice round trips passed on Windows and Ubuntu, including selected-sheet exports and literal CSV values. Ubuntu desktop verification reopened a converted workbook and read its sheet list. Windows desktop verification exported Markdown to DOCX and the existing report to a five-page PDF, and checked the layout at 390 pixels. The existing Office PDF regression checks passed on Ubuntu.

## Beta installers

The owner approved the Windows x64 NSIS installer and Ubuntu 24.04 amd64 Debian package on BYCR-124. The Windows beta uses a separate checksum-verified setup script for QPDF, FFmpeg, Poppler, and cwebp. Ubuntu uses distribution dependencies. LibreOffice, OCR and Chromium use installed system tools. GitHub publishes the verified packages and checksums on a beta tag after native engine checks and installer smoke tests pass. See the [installation guide](install.md).

The owner approved a one-click Windows install on BYCR-125. The NSIS installer runs the checksum-verified engine setup after copying ByteCraft, so users don't run a separate script. Failed downloads leave a working installation and a prompt to rerun the installer, which fetches only missing engines. Uninstalling with app data removal also removes the downloaded engines. The installers don't redistribute the engine binaries. The README links directly to the latest release assets, and releases are published as the latest release so those links stay stable.

BYCR-126 rewrites the README for end users with the Windows download, a one-command Ubuntu install, first steps, a summary of each Studio and troubleshooting. Detailed tool instructions move to the [user guide](user-guide.md) and build and test notes to the [development notes](development.md).

BYCR-127 moves the app to version 0.1.1. Installers compare app versions, and a pre-release such as 0.1.0-beta.3 sorts below the installed 0.1.0, so the Windows installer would refuse it. Each beta now raises the patch version, and its tag takes the form `v<version>-beta.<n>`. CI checks that the Tauri, npm and Cargo versions agree and that a release tag matches them before building.

The owner chose the MIT License and SignPath Foundation code signing on BYCR-128. The release workflow signs the Windows installer through SignPath once its token is configured, checks the Authenticode signature and otherwise publishes unsigned. The [code signing page](code-signing.md) records the policy, privacy statement and setup steps.

BYCR-130 skips CI for branch pushes and pull requests that change only Markdown files or the `docs` folder. Any code or workflow change still runs the full checks, and release tags always do. A required status check on pull requests would wait indefinitely for a docs-only change, so revisit this filter before requiring checks.

## Delivery milestones

| Milestone | Evidence required |
| --- | --- |
| Architecture review | Environment facts, exact tool catalog, dependency and licensing risks, security and testing plans |
| Foundation | Static desktop shell, typed bridge, safe output path, bounded job lifecycle, Linux and Windows CI |
| PDF workflow | Real PDF fixtures through drag-and-drop, organization, compression, validation, and result inspection |
| Remaining studios | Native engine capabilities verified against installed and packaged builds |
| Beta | All 70 tools meet the spec definition of done and native packages install and run on both platforms |

See the [28-day roadmap](roadmap.md), [tool catalog](tool-catalog.md), [security plan](security.md), and [testing plan](testing.md). If schedule pressure grows, reduce optional format breadth before reducing data safety or verification.

The owner requested a usability redesign after the ten tools shipped. BYCR-79 provides file-first and tool-first entry, a compatible tool list alongside the image, and a compact tool selector on small screens. The desktop bundles the Namib Dune photograph for offline use. [Image credit: NASA/JPL-Caltech/MSSS](https://science.nasa.gov/photojournal/two-sizes-of-ripples-on-surface-of-martian-sand-dune/)

## Shared jobs workspace

The owner approved a batch queue, named presets, recent jobs, and file capability details. The Jobs workspace uses the existing processing adapters and native file dialogs. BYCR-107 runs a reviewed selection of up to 32 files sequentially with cancellation and per-file results. BYCR-108 saves named operation settings on the device. BYCR-109 records up to 50 recent batch results with an opt-out, a clear action, and output folder access. BYCR-110 adds file inspection before processing and CSV to JSON batching. The shared operations cover PDF compression, image conversion, video lossless compression, archive extraction, and CSV conversion.

Desktop verification used real files on both platforms. Windows WebView2 converted two BMPs to PNG, checked decoded dimensions, and exercised preset saving, history, and the output folder action. Ubuntu WebKitGTK converted a CSV to JSON, checked the output contents, and exercised file details and clearing history. Both used the source-folder destination shortcut. The custom folder picker did not complete under the native dialog automation used for this pass.
