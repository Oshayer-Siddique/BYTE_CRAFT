# ByteCraft dependency and capability matrix

Installation observations are from the [environment report](environment-report.md). Proposed runtimes require version pins, platform capability probes, provenance and redistribution review before packaging.

| Dependency | Observed | Purpose and strategy | Release review |
| --- | --- | --- | --- |
| Rust and Cargo | Absent | Install with user-level rustup and pin a supported stable toolchain | Development only |
| Node and npm | 24.22.3 and 11.19.1 | Use existing user toolchain and commit npm lockfile | Development only |
| Tauri WebKitGTK and related headers | pkg-config absent, headers unverified | Install documented Ubuntu prerequisites, verify native Linux and Windows WebView2 | Runtime webview requirements by OS |
| QPDF and Zopfli | QPDF absent, Zopfli build support unverified | Pin and probe QPDF sidecar, optional Zopfli build for benchmarks | Review binary and linked codec notices |
| PDFium and PDF.js | Unverified | Pin candidate native PDFium build and evaluate PDF.js for preview | Review native third-party notices and web asset licenses |
| FFmpeg and FFprobe | Absent | Probe actual supported codecs, containers and encoders in pinned build | Audit configure flags, GPL components, source obligations and codec patent exposure |
| LibreOffice | System executable for Office to PDF | Use a private headless profile, disable macros and linked updates, and verify exported PDFs with QPDF | Bundled distribution requires an audit of exact versions and filters |
| Poppler and cwebp | System executables for PDF export | Render with pdftocairo, extract with pdftotext and pdfimages, and encode WebP with cwebp | Windows test archives are pinned by checksum. Bundled distribution requires a license review |
| Pandoc | Absent | Pinned adapter for verified text and markup routes | Review GPL obligations and dependencies before redistribution |
| Rust zip and tar | Pinned libraries for ZIP, TAR, and TAR.GZ creation | Stream selected files and verify output with existing flate2 for GZIP | Exact ZIP version is pinned for the bounded central-directory preflight API |
| sevenz-rust2, bzip2, xz2, zstd | Pinned archive codecs | 7Z and compressed TAR support with bounded extraction, AES-256 via zip and sevenz-rust2 | No separate archive executable required |
| libarchive and 7-Zip | 7z/7zz absent, libarchive unverified | Evaluate against selected archive features and extraction limits | Review 7-Zip components and RAR restrictions before any RAR support |
| Image codecs | WebP and HEIF runtime libraries present, development support unverified, AVIF unverified | Images to PDF uses pinned image 0.25.10 with JPEG, PNG, WebP, BMP, and TIFF decoders and flate2 1.1.11 for lossless PDF streams | Image Studio also enables the pinned image codec’s GIF support with gif 0.14.2 and color_quant 1.1.0. SVG and text watermark rendering use the installed Chromium browser. |
| JBIG2 and JPEG 2000 | Unverified | Candidate benchmark dependencies only | Verify exact codec build, licensing and Windows/Linux reader compatibility |

Use the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), [QPDF manual](https://qpdf.readthedocs.io/en/stable/cli.html), and [FFmpeg legal guidance](https://ffmpeg.org/legal.html). Record each shipped binary version, build flags, provenance, license text, and notices in the release licensing record. System detection is a development aid until the installer and capability tests establish an end-user route.
