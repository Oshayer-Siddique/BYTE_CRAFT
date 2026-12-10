# ByteCraft --- Codex Master Project Specification

> **Purpose:** This document is the primary engineering context for
> Codex when working on ByteCraft on the Ubuntu development machine.
>
> **Status:** v0.1 scope frozen for the first 4-week development sprint.
>
> **Development model:** AI-assisted implementation with Codex. The
> human owner makes product/architecture decisions, runs and verifies
> outputs, reviews changes, and approves scope. Codex writes
> implementation code, tests, scripts, documentation, and build
> configuration.
>
> **Core principle:** Do not optimize for feature-count theater.
> ByteCraft v0.1 targets exactly **70 user-facing tools**, but a tool is
> complete only when it works on real files, handles errors safely, has
> automated tests, validates output, and works in the supported
> Windows/Linux packaging targets.

------------------------------------------------------------------------

# 1. Product Identity

## 1.1 Name

**ByteCraft**

Working tagline:

> **Convert. Compress. Craft. Locally.**

ByteCraft is an open-source, privacy-first, local-first desktop
application for processing files.

It should combine the practical file-processing capabilities users
commonly need from multiple categories of software:

-   PDF utilities
-   file converters
-   image compressors/converters
-   basic video conversion/compression
-   basic audio conversion/compression
-   Office/document conversion
-   archive utilities
-   structured-data conversion
-   checksums and file verification

ByteCraft is **not** a cloud SaaS product.

ByteCraft v0.1 contains **no runtime AI features**.

AI/Codex is used to develop ByteCraft, but the released application
itself should not require an LLM, API key, account, cloud connection, or
AI model.

------------------------------------------------------------------------

# 2. Product Mission

Build a polished desktop application that lets a user:

1.  Install ByteCraft.
2.  Open it without installing Rust, Node.js, npm, or development tools.
3.  Drag one or more files into the application.
4.  Have ByteCraft identify the file type safely.
5.  Show only valid operations for that file.
6.  Configure the operation.
7.  Process the file locally.
8.  See progress and meaningful errors.
9.  Preview/inspect results where practical.
10. Save output locally.

The primary value proposition is:

> **Your files stay on your computer.**

No mandatory uploads. No mandatory cloud processing. No mandatory
accounts. No telemetry by default.

------------------------------------------------------------------------

# 3. First-Release Scope

ByteCraft v0.1 targets exactly **70 user-facing processing tools**.

  Area                            Tools
  ---------------------------- --------
  PDF                                32
  Images                             10
  Video                               8
  Audio                               7
  Documents                           5
  Archives                            5
  Data / developer utilities          3
  **Total**                      **70**

PDF is the flagship module and receives the most engineering and testing
attention.

A "tool" may support many formats or conversion routes. For example,
Universal Image Converter counts as one tool even if it supports dozens
of format pairs.

------------------------------------------------------------------------

# 4. Explicit Non-Goals for v0.1

Do **not** expand the sprint to include these unless the owner
explicitly changes scope:

-   runtime LLM/AI features
-   OCR
-   AI summarization/chat
-   PDF-to-perfect-editable-Word reconstruction
-   PDF-to-perfect-editable-PowerPoint reconstruction
-   PDF-to-perfect-Excel reconstruction
-   full existing-text PDF editing
-   Adobe Acrobat replacement
-   advanced PDF form designer
-   certificate-based digital-signature infrastructure
-   professional nonlinear video timeline editor
-   multitrack DAW/audio editor
-   AI image background removal
-   AI upscaling
-   CAD conversion
-   3D model conversion
-   cloud storage
-   user accounts
-   subscriptions/payments
-   collaborative editing
-   server-side processing
-   Kubernetes
-   Kafka
-   Redis
-   microservices
-   custom media codecs
-   custom PDF renderer
-   custom Office renderer

Use mature libraries and native engines instead of reimplementing codecs
or document renderers.

------------------------------------------------------------------------

# 5. Supported Platforms

Initial release targets:

## Windows

-   Windows 10/11 x86-64
-   installer executable
-   MSI if practical
-   portable distribution may be added if packaging remains reliable

## Linux

Primary development environment is Ubuntu Linux.

Initial Linux distribution target:

-   modern x86-64 Linux
-   AppImage preferred for broad distribution
-   `.deb` for Debian/Ubuntu
-   RPM is optional/stretch for v0.1

Do not claim support for every Linux distribution unless tested.

Future ARM support is outside the first sprint unless it comes
essentially for free.

------------------------------------------------------------------------

# 6. End-User Hardware Target

ByteCraft must not require a dedicated GPU.

## Minimum design target

-   x86-64 CPU
-   2 cores / 4 threads preferred
-   4 GB RAM
-   several GB free storage depending on operation
-   no dedicated GPU
-   supported Windows/Linux installation

## Recommended

-   4--6 CPU cores
-   8 GB RAM
-   SSD
-   no dedicated GPU required

## Power user

-   8+ cores
-   16--32 GB RAM
-   NVMe SSD
-   optional NVIDIA/AMD/Intel hardware video encoder

The number of tools must not make idle memory usage excessive.

Large-file processing must use streaming/bounded-memory approaches
whenever technically possible.

------------------------------------------------------------------------

# 7. Development Machine: Mandatory Environment Discovery

**Codex must not assume what is installed on the Ubuntu laptop.**

Before substantial implementation, inspect the machine and write/update:

`docs/environment-report.md`

The report must include actual command output or concise derived facts.

## 7.1 Operating system

Inspect:

``` bash
uname -a
cat /etc/os-release
uname -m
```

Record:

-   Ubuntu version
-   kernel
-   architecture

## 7.2 CPU and memory

Inspect:

``` bash
lscpu
free -h
nproc
```

Record:

-   CPU model
-   physical/logical core information when available
-   RAM
-   architecture

## 7.3 Storage

Inspect:

``` bash
df -h
lsblk
```

Record relevant development filesystem capacity/free space.

Do not expose private mount names or unrelated sensitive information in
public documentation.

## 7.4 GPU

Safely inspect available hardware using commands that exist, for
example:

``` bash
lspci | grep -Ei 'vga|3d|display'
nvidia-smi
```

Failure of `nvidia-smi` is not an error if no NVIDIA driver/device
exists.

Record only relevant capability information.

## 7.5 Development toolchain

Inspect:

``` bash
git --version
rustc --version
cargo --version
rustup --version
node --version
npm --version
```

Also check for:

``` bash
pnpm --version
corepack --version
```

Do not install alternative package managers without a reason.

The machine is known to have recently reported Node.js and npm in the
user's shell, but Codex must still verify the current environment.

Important: if Node/npm is installed through a user-level version manager
such as NVM, do not use `sudo npm`. Preserve user-level toolchain
management.

## 7.6 Native processing dependencies

Check, do not assume:

``` bash
ffmpeg -version
ffprobe -version
qpdf --version
libreoffice --version
pandoc --version
```

Also investigate availability/version/packaging needs for:

-   PDFium
-   libarchive or chosen archive backend
-   WebP tools/libraries
-   AVIF libraries
-   HEIF/HEIC libraries if planned
-   7z/7-Zip-compatible backend
-   Tauri Linux system dependencies

Create a dependency matrix:

  -------------------------------------------------------------------------------------
  Dependency   Installed?   Version     Needed for  Bundle/system/install   License
                                                    strategy                notes
  ------------ ------------ ----------- ----------- ----------------------- -----------

  -------------------------------------------------------------------------------------

Never silently depend on a command that exists only on the developer
machine.

------------------------------------------------------------------------

# 8. Technology Stack

## 8.1 Desktop

-   **Tauri 2**

Responsibilities:

-   desktop shell
-   secure frontend/backend bridge
-   file dialogs
-   filesystem permissions
-   desktop packaging
-   updater only if deliberately added later

## 8.2 Frontend

-   **Next.js**
-   **TypeScript**
-   static export compatible with Tauri
-   **Tailwind CSS**
-   **shadcn/ui**
-   **Zustand** for client state where appropriate

No Next.js server dependency in the installed desktop application.

Example design constraint:

``` ts
const nextConfig = {
  output: "export",
  images: {
    unoptimized: true,
  },
};
```

Do not put core file-processing logic in Next.js API routes or server
actions.

## 8.3 Backend/core

Primary language:

-   **Rust**

Expected supporting crates/technologies include, after verification:

-   Tokio --- async orchestration
-   Rayon --- bounded CPU parallelism
-   Serde --- serialization
-   tracing --- structured diagnostics
-   thiserror --- typed library errors
-   anyhow --- application-boundary context where appropriate
-   SQLite/SQLx only for local app state/history if needed

Avoid unnecessary dependencies.

## 8.4 Native/external engines

Potentially:

-   FFmpeg / FFprobe --- video/audio
-   QPDF --- PDF structural/security operations
-   PDFium --- PDF rendering/text extraction where appropriate
-   LibreOffice headless --- Office conversion
-   Pandoc --- markup/document conversions
-   native Rust image/archive/data crates where mature

Every external dependency requires:

1.  capability justification
2.  version strategy
3.  invocation abstraction
4.  error handling
5.  availability detection
6.  packaging strategy
7.  license review

------------------------------------------------------------------------

# 9. Architectural Principles

## 9.1 Core must be independent of UI

The processing engine must not depend on React/Next.js/Tauri UI
concepts.

Desired direction:

``` text
UI
 ↓
Tauri commands
 ↓
application/service layer
 ↓
ByteCraft core
 ↓
tool registry / scheduler
 ↓
format engines
 ↓
native libraries / subprocess adapters
```

A future CLI should be able to reuse the same core.

## 9.2 Typed operations

Do not implement the backend as arbitrary shell strings.

Bad architecture:

``` text
frontend sends: "ffmpeg -i ... arbitrary command ..."
```

Required architecture:

``` text
frontend sends typed operation request
        ↓
Rust validates request
        ↓
registered tool implementation
        ↓
safe argument construction
        ↓
controlled process execution
```

Never pass untrusted user strings through a shell.

Prefer direct process argument arrays.

## 9.3 Tool registry

Every user-facing tool should have metadata such as:

-   stable tool ID
-   display name
-   category
-   supported input formats
-   supported output formats
-   option schema
-   capability requirements
-   whether batching is supported
-   estimated resource class
-   implementation status
-   experimental/stable status

## 9.4 Format registry

Formats should have canonical internal IDs independent of file
extensions.

Track:

-   extensions
-   MIME types
-   magic/signature detection
-   category
-   codecs/container distinctions where needed
-   readable/writable support
-   dependency requirements

Do not trust extension alone.

## 9.5 Job model

Every processing operation should become a job with:

-   job ID
-   tool ID
-   input(s)
-   output destination
-   validated options
-   queued/running/succeeded/failed/cancelled state
-   progress
-   stage
-   timestamps
-   warnings
-   structured error
-   result metadata

## 9.6 Cancellation

Long-running operations must support cancellation where technically
possible.

Subprocess trees must not remain orphaned after cancellation.

## 9.7 Atomic output

Whenever possible:

1.  create output in a controlled temporary location
2.  validate result
3.  atomically move/rename into final destination

Do not destroy the user's original file.

Overwrite must require explicit policy/confirmation.

------------------------------------------------------------------------

# 10. Suggested Cargo Workspace

Codex may refine names, but preserve modular boundaries.

``` text
bytecraft/
├── Cargo.toml
├── README.md
├── LICENSE
├── AGENTS.md
├── CONTRIBUTING.md
├── SECURITY.md
│
├── crates/
│   ├── bytecraft-core/
│   ├── bytecraft-common/
│   ├── format-detector/
│   ├── tool-registry/
│   ├── job-scheduler/
│   ├── process-runner/
│   ├── resource-manager/
│   ├── pdf-engine/
│   ├── image-engine/
│   ├── video-engine/
│   ├── audio-engine/
│   ├── document-engine/
│   ├── archive-engine/
│   └── data-engine/
│
├── apps/
│   ├── desktop/
│   │   ├── frontend/
│   │   └── src-tauri/
│   └── cli/
│
├── tests/
│   ├── fixtures/
│   ├── integration/
│   ├── golden/
│   ├── corrupted/
│   └── large/
│
├── docs/
│   ├── architecture.md
│   ├── environment-report.md
│   ├── dependencies.md
│   ├── formats.md
│   ├── tool-catalog.md
│   ├── testing.md
│   ├── packaging.md
│   ├── security.md
│   └── licenses.md
│
└── scripts/
```

Do not create complexity solely to match this tree. Prefer clean,
compilable boundaries.

------------------------------------------------------------------------

# 11. The Exact 70 v0.1 Tools

# PDF Studio --- Tools 1--32

PDF is the flagship.

## 1. Merge PDF

Requirements:

-   multiple PDFs
-   user-defined order
-   preserve pages
-   handle encrypted input only after authorized password handling
-   validate final PDF
-   report failures per input

## 2. Split PDF

Modes:

-   page ranges
-   every page
-   every N pages
-   selected ranges into separate outputs

## 3. Extract PDF Pages

-   selected page numbers/ranges
-   one combined output or separate files where UI allows

## 4. Remove PDF Pages

-   selected pages/ranges
-   prevent invalid zero-page result unless explicitly supported

## 5. Reorder PDF Pages

-   visual thumbnail ordering
-   backend accepts explicit page order
-   deterministic output

## 6. Rotate PDF Pages

-   90°
-   180°
-   270°
-   selected pages
-   all pages

## 7. Duplicate PDF Pages

-   duplicate one/multiple selected pages
-   insert copies at chosen position

## 8. Insert PDF Pages

-   insert pages from another PDF
-   choose insertion point
-   select source range

## 9. Insert Blank Pages

-   before/after selected page
-   standard/custom dimensions
-   portrait/landscape

## 10. Reverse PDF Pages

-   reverse all pages
-   selected range if practical

## 11. Crop PDF

-   visual crop rectangle
-   numeric margins
-   selected/all pages

## 12. Resize PDF Pages

Presets:

-   A3
-   A4
-   A5
-   Letter
-   Legal
-   custom dimensions

Clearly define whether content is scaled, centered, or only page boxes
are changed.

## 13. Compress PDF

Modes:

-   lossless/structural
-   balanced
-   strong
-   custom

Controls where supported:

-   image quality
-   image downsampling
-   DPI
-   grayscale
-   metadata removal

## 14. Target-Size PDF Compression

User specifies target KB/MB.

Implementation should use bounded iterative search/heuristics.

Never promise exact size.

Report:

-   target
-   achieved size
-   quality settings
-   warning if target is infeasible without unacceptable degradation

## 15. Optimize PDF

Potential operations:

-   stream optimization
-   object/resource cleanup
-   duplicate resource reduction where supported
-   metadata cleanup
-   web/linearized output
-   structural normalization

## 16. Images → PDF

Inputs:

-   JPG/JPEG
-   PNG
-   WebP
-   BMP
-   TIFF where supported

Features:

-   multiple images
-   reorder
-   margins
-   page size
-   fit/fill
-   orientation

## 17. PDF → JPG

-   page selection
-   configurable DPI
-   JPEG quality

## 18. PDF → PNG

-   page selection
-   configurable DPI
-   transparency behavior documented

## 19. PDF → WebP

-   page selection
-   quality
-   DPI

## 20. PDF → Text

-   extract embedded/selectable text
-   preserve page boundaries optionally
-   clearly report scanned/image-only PDFs as having no extractable text
-   OCR is not part of v0.1

## 21. Office → PDF

Support via verified conversion engine:

-   DOC/DOCX
-   XLS/XLSX
-   PPT/PPTX
-   ODT
-   ODS
-   ODP

Conversion fidelity depends on fonts and LibreOffice compatibility.

## 22. HTML / Markdown / TXT → PDF

Use appropriate engines.

Security: do not allow unsafe remote resource behavior by default.

## 23. Add Text Watermark

Controls:

-   text
-   font
-   size
-   opacity
-   rotation
-   position
-   page range

## 24. Add Image Watermark

Controls:

-   image
-   scale
-   opacity
-   rotation
-   position
-   page range

## 25. Add Page Numbers

Controls:

-   page range
-   start number
-   number format
-   prefix/suffix
-   position
-   margins
-   font/size

## 26. Header & Footer

-   custom text
-   page range
-   left/center/right alignment
-   basic page-number tokens if architecture supports them

## 27. Add Text to PDF

This means **overlay new text**, not edit existing PDF text.

-   position
-   font
-   size
-   color
-   rotation where practical

## 28. Add Image to PDF

-   place image overlay
-   scale
-   position
-   page selection

## 29. Protect PDF

-   password encryption
-   owner/user permissions where chosen backend safely supports them
-   modern encryption settings
-   never invent proprietary security claims

## 30. Unlock PDF

-   user must provide valid password
-   remove supported encryption for authorized document
-   fail clearly for unsupported encryption

## 31. PDF Metadata Manager

View/edit/remove supported metadata:

-   title
-   author
-   subject
-   keywords
-   creator/producer where appropriate
-   timestamps where safe/meaningful

## 32. Extract PDF Images

-   extract embedded raster images where technically possible
-   distinguish extraction from rendering entire pages
-   preserve original encoded resource where practical

------------------------------------------------------------------------

# Image Studio --- Tools 33--42

## 33. Universal Image Converter

Target common formats:

-   JPG/JPEG
-   PNG
-   WebP
-   BMP
-   TIFF
-   GIF
-   AVIF where verified
-   ICO where appropriate

SVG is handled by tool 41.

Never claim every pair supports every property.

## 34. Image Compressor

-   JPEG quality
-   PNG optimization
-   WebP lossy/lossless
-   AVIF where supported
-   metadata policy
-   before/after size

## 35. Target-Size Image Compression

-   target KB/MB
-   iterative quality search
-   optional resize fallback
-   report achieved size

## 36. Resize Image

-   exact dimensions
-   percentage
-   preserve aspect ratio
-   fit/fill behavior
-   high-quality resampling

## 37. Crop Image

-   explicit coordinates
-   visual crop
-   common aspect ratios

## 38. Rotate & Flip Image

-   90/180/270
-   horizontal flip
-   vertical flip

## 39. Image Watermark

-   text/image watermark
-   position
-   scale
-   opacity

## 40. Image Metadata Cleaner

-   inspect metadata
-   remove EXIF/GPS where supported
-   optionally preserve orientation correctly

## 41. SVG Converter

SVG to:

-   PNG
-   JPG
-   WebP
-   PDF where verified

Treat SVG as untrusted input.

## 42. GIF Tools

-   create GIF from images
-   extract GIF frames
-   frame duration/basic loop settings

No advanced GIF editor.

------------------------------------------------------------------------

# Video Studio --- Tools 43--50

Use FFmpeg/FFprobe behind a safe Rust adapter.

## 43. Universal Video Converter

Common target containers/codecs, depending on bundled FFmpeg
capabilities:

-   MP4
-   MKV
-   MOV
-   WebM
-   AVI where useful

Expose codec/container compatibility rather than allowing invalid
combinations.

## 44. Video Compressor

Controls:

-   codec
-   quality/CRF or equivalent
-   bitrate
-   resolution
-   FPS
-   audio bitrate
-   preserve/remove audio

## 45. Target-Size Video Compression

Calculate bitrate budget from:

-   duration
-   target size
-   audio bitrate
-   container overhead allowance

Use two-pass encoding when appropriate.

Never guarantee byte-exact result.

## 46. Trim Video

-   start time
-   end time/duration
-   fast stream-copy mode where valid
-   accurate re-encode mode

## 47. Merge Videos

-   validate compatibility
-   stream-copy when safe
-   controlled re-encode when needed
-   clear warning about mismatched resolution/codecs

## 48. Extract Audio from Video

Targets may include:

-   MP3
-   AAC/M4A
-   WAV
-   FLAC
-   Opus where supported

## 49. Video → GIF

Controls:

-   start/end
-   dimensions
-   FPS
-   palette optimization where practical

## 50. Video Frame / Thumbnail Extractor

-   frame at timestamp
-   periodic frames
-   thumbnail generation

------------------------------------------------------------------------

# Audio Studio --- Tools 51--57

## 51. Universal Audio Converter

Common formats:

-   MP3
-   WAV
-   FLAC
-   AAC
-   M4A
-   OGG
-   Opus
-   AIFF where supported

## 52. Audio Compressor

-   codec
-   bitrate
-   sample rate
-   channels
-   quality modes where supported

## 53. Trim Audio

-   start/end
-   accurate output
-   stream-copy when valid

## 54. Merge Audio

-   sequential merge
-   compatibility validation
-   controlled conversion where necessary

## 55. Normalize Volume

Use established loudness/normalization filters.

Document whether normalization is peak or loudness based.

## 56. Audio Speed Changer

-   common speed range
-   preserve pitch where chosen implementation supports it
-   validate filter limits

## 57. Audio Metadata Editor

View/edit/remove supported tags:

-   title
-   artist
-   album
-   track
-   year/date
-   genre
-   cover art where supported

------------------------------------------------------------------------

# Document Studio --- Tools 58--62

## 58. Word Document Converter

Routes among supported formats such as:

-   DOC
-   DOCX
-   ODT
-   RTF
-   TXT
-   HTML

Use LibreOffice/Pandoc only where conversion is verified.

## 59. Spreadsheet Converter

Routes among:

-   XLS
-   XLSX
-   ODS
-   CSV
-   TSV

Warn about information loss when converting rich spreadsheets to flat
text formats.

## 60. Presentation Converter

Routes among:

-   PPT
-   PPTX
-   ODP

PDF conversion is exposed in PDF tool 21.

## 61. Markdown Converter

Markdown to supported:

-   HTML
-   TXT
-   DOCX
-   PDF through PDF tool integration
-   other Pandoc-supported targets only after verification

## 62. HTML / Text Converter

Support sensible routes among:

-   HTML
-   TXT
-   RTF where verified
-   Markdown where conversion quality is acceptable

Do not market arbitrary conversions merely because Pandoc accepts a
format.

------------------------------------------------------------------------

# Archive Studio --- Tools 63--67

## 63. Create Archive

Target:

-   ZIP
-   7Z where supported
-   TAR
-   TAR.GZ
-   TAR.BZ2
-   TAR.XZ
-   TAR.ZST

## 64. Extract Archive

Target extraction:

-   ZIP
-   7Z
-   TAR variants
-   GZIP/BZIP2/XZ/Zstandard streams
-   RAR extraction only if dependency/license strategy is acceptable

Mandatory protections:

-   path traversal
-   absolute paths
-   unsafe symlinks
-   decompression bombs
-   unreasonable file counts/sizes

## 65. Archive Converter

Convert by controlled extract + rearchive.

Never mutate original archive.

## 66. Password-Protected Archive

Support only formats/backends with properly verified encryption.

Likely:

-   ZIP
-   7Z

Clearly document encryption algorithm/capabilities.

## 67. Archive Inspector

Without full extraction where possible:

-   entries
-   paths
-   compressed/uncompressed sizes
-   timestamps
-   compression methods
-   integrity test where backend supports it

------------------------------------------------------------------------

# Data / Developer Utilities --- Tools 68--70

## 68. Structured Data Converter

Routes among structurally compatible:

-   JSON
-   YAML
-   TOML
-   XML

Important: these data models are not perfectly equivalent.

Detect and warn about lossy/ambiguous conversions.

## 69. CSV / TSV / JSON Converter

-   CSV ↔ TSV
-   CSV/TSV → JSON
-   JSON → CSV only for compatible tabular structures
-   delimiter/quote/header controls
-   encoding validation

## 70. File Checksum Tool

Calculate:

-   SHA-256
-   SHA-512
-   BLAKE3
-   MD5 for compatibility only

Support checksum verification.

UI must not imply MD5 is collision-resistant security.

Use streaming hashing for large files.

------------------------------------------------------------------------

# 12. Platform Features That Do Not Count Toward the 70

These are mandatory infrastructure, not user-facing tool-count padding.

## 12.1 Drag and drop

-   files
-   multiple files
-   folders where tool supports them

## 12.2 Automatic file detection

Use:

1.  magic/signature detection
2.  structural probing where needed
3.  MIME hints
4.  extension only as a secondary signal

Conflicting extension/signature should produce a warning.

## 12.3 Job queue

-   queue jobs
-   bounded concurrency
-   pause future jobs if supported
-   cancel
-   retry
-   clear completed

## 12.4 Progress

Show:

-   operation
-   stage
-   percentage when measurable
-   elapsed time
-   output path
-   warnings

Do not fake progress percentages.

## 12.5 Batch processing

Tools that naturally support batches should reuse the same scheduler.

Do not create one thread/process per file without bounds.

## 12.6 Output naming

Default safe pattern.

Never overwrite source by accident.

Handle collisions deterministically.

## 12.7 History

Optional local history should store metadata, not copies of users'
private files.

Provide clear-history action.

## 12.8 Settings

Potential settings:

-   output folder
-   temporary folder
-   CPU usage
-   concurrent jobs
-   hardware acceleration preference
-   default image/video quality
-   theme
-   history policy

------------------------------------------------------------------------

# 13. Resource Management

Create a central resource manager.

It should understand:

-   logical CPU count
-   configured CPU limit
-   available memory estimates
-   free disk/temp space
-   active jobs
-   resource class of each job
-   hardware video encoder availability

## 13.1 Concurrency

Never use unbounded concurrency.

Examples:

-   small metadata jobs can run concurrently
-   PDF rendering may be limited
-   image batches use bounded Rayon pools
-   video encoding should usually have very low concurrency
-   LibreOffice conversion should be serialized or carefully isolated if
    required for stability

## 13.2 Streaming

Do not read entire large files into memory without justification.

Mandatory streaming candidates:

-   checksums
-   archive I/O
-   file copy
-   media processing via FFmpeg
-   large text/data where architecture supports streaming

## 13.3 Disk-space checks

Large jobs may require temporary output.

Before processing, estimate required space when practical.

If space is insufficient, fail before doing destructive/expensive work.

## 13.4 Temp files

Use an application-controlled temp directory.

Requirements:

-   unique job directories
-   cleanup on success
-   cleanup on failure
-   best-effort startup cleanup of stale ByteCraft temp directories
-   never delete arbitrary paths

------------------------------------------------------------------------

# 14. Safe Subprocess Execution

External programs such as FFmpeg, QPDF, LibreOffice, and Pandoc must be
wrapped by dedicated Rust adapters.

Rules:

-   never execute through `sh -c` for normal operations
-   construct arguments as discrete values
-   canonicalize/validate paths appropriately
-   capture stdout/stderr
-   parse progress only from documented/stable output where practical
-   timeout where appropriate
-   cancellation must terminate child processes
-   redact passwords from logs
-   do not log sensitive document contents
-   record dependency version in diagnostics

Create adapters such as:

``` text
process-runner/
pdf-engine/adapters/qpdf
video-engine/adapters/ffmpeg
audio-engine/adapters/ffmpeg
document-engine/adapters/libreoffice
document-engine/adapters/pandoc
```

------------------------------------------------------------------------

# 15. Security Requirements

Treat every input file as untrusted.

## 15.1 General

Protect against:

-   command injection
-   path traversal
-   malicious filenames
-   output path escape
-   oversized inputs
-   decompression bombs
-   malformed files
-   corrupted PDFs
-   hostile SVG
-   dangerous HTML external resources
-   archive symlink attacks
-   temporary-file races
-   accidental overwrite

## 15.2 Originals

Default behavior:

> Never modify the original file in place.

If an operation conceptually modifies a file, produce a new output
unless the user explicitly chooses an overwrite mode that has been
safely designed.

## 15.3 Passwords

-   never persist document/archive passwords in history
-   never print passwords in logs
-   minimize password lifetime in memory where practical
-   never put secrets into shell command strings

## 15.4 HTML/SVG

Rendering/conversion must consider remote resource loading and script
behavior.

Default toward offline/no-network processing.

## 15.5 Logging

Logs should contain:

-   tool ID
-   job ID
-   stage
-   dependency
-   duration
-   structured error

Avoid:

-   file contents
-   passwords
-   unnecessary personally identifying paths in telemetry

There is no mandatory telemetry.

------------------------------------------------------------------------

# 16. Error Model

Do not expose raw stack traces as the primary user error.

Rust should use structured errors such as conceptual categories:

``` text
UnsupportedFormat
InvalidInput
CorruptInput
PasswordRequired
IncorrectPassword
DependencyUnavailable
DependencyFailed
InsufficientDiskSpace
PermissionDenied
OutputExists
Cancelled
Timeout
ResourceLimit
ConversionFailed
ValidationFailed
InternalError
```

Each should have:

-   developer context
-   safe user-facing message
-   optional remediation
-   source error chain for logs

------------------------------------------------------------------------

# 17. Output Validation

A subprocess returning exit code 0 is **not enough**.

Validate outputs.

Examples:

## PDF

-   file exists
-   nonzero size
-   parses successfully
-   expected page count where predictable
-   encryption state when relevant

## Images

-   decoder can reopen output
-   expected dimensions/format

## Video/audio

-   FFprobe recognizes output
-   expected stream types
-   duration within tolerance where relevant

## Archives

-   archive can be reopened/listed
-   integrity test where available

## Data

-   parser can read output
-   schema/row expectations where deterministic

------------------------------------------------------------------------

# 18. Testing Standard

A tool is not complete because it compiles.

Definition of done:

``` text
implementation
→ unit tests
→ integration tests
→ fixture tests
→ malformed-input tests
→ cancellation/resource tests where relevant
→ output validation
→ Windows verification
→ Linux verification
→ documentation
```

## 18.1 Fixture library

Create legal test fixtures generated by the project or otherwise safe to
redistribute.

For each relevant format include:

-   tiny valid
-   normal valid
-   unusual but valid
-   malformed/corrupted
-   empty/minimal where valid
-   unicode filename
-   filename with spaces
-   long-ish filename
-   large fixture generated during tests when possible rather than
    committed

PDF fixtures should cover:

-   one page
-   many pages
-   mixed page sizes
-   rotation
-   embedded images
-   selectable text
-   encrypted PDF
-   metadata
-   malformed PDF

Media fixtures should cover:

-   different codecs
-   no-audio video
-   audio-only where applicable
-   variable frame rate if supported
-   unusual dimensions
-   metadata

## 18.2 Rust quality gate

Before merging meaningful backend changes:

``` bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Use additional feature/platform checks as workspace grows.

## 18.3 Frontend quality gate

Configure and run:

``` bash
npm run lint
npm run typecheck
npm run test
npm run build
```

Add Playwright for high-value desktop/webview flows when practical.

## 18.4 No fake tests

Codex must never:

-   claim tests passed without running them
-   replace real assertions with `assert!(true)`
-   disable failing tests merely to obtain green CI
-   mock the entire processing engine in integration tests
-   silently skip dependency tests without reporting why

------------------------------------------------------------------------

# 19. Benchmarking

Performance is important but correctness comes first.

Benchmark representative operations:

-   merge 100 PDFs
-   split large PDF
-   render PDF pages
-   compress image batch
-   hash multi-GB generated file
-   archive directory
-   video transcode sample

Measure:

-   elapsed time
-   peak memory where practical
-   output size
-   CPU utilization
-   correctness

Do not optimize based only on synthetic microbenchmarks.

------------------------------------------------------------------------

# 20. UI/UX Direction

ByteCraft should feel like a polished desktop utility, not an admin
dashboard.

## 20.1 Home

Suggested primary experience:

``` text
ByteCraft
Convert. Compress. Craft. Locally.

┌──────────────────────────────────────┐
│ Drop files here                     │
│ or Browse                           │
└──────────────────────────────────────┘

PDF   Image   Video   Audio
Docs  Archive Data
```

## 20.2 Smart tool selection

When a PDF is dropped:

``` text
PDF detected

Recommended:
Compress PDF
Merge PDF
Split PDF
PDF → Image
Protect PDF
...
```

When a video is dropped, do not show irrelevant PDF tools.

## 20.3 PDF workspace

PDF needs a richer workspace:

-   thumbnail sidebar
-   page selection
-   drag/drop reordering
-   zoom
-   page preview
-   operation toolbar
-   properties/settings panel
-   processing/result view

Use PDF.js for frontend viewing if it fits Tauri packaging and security
requirements.

The viewer is not the authoritative processing engine.

## 20.4 Results

Every processing result should clearly show:

-   success/failure
-   input size
-   output size
-   percentage saved when meaningful
-   output location
-   open file
-   open containing folder
-   process another

------------------------------------------------------------------------

# 21. Compression Philosophy

Compression is a major ByteCraft differentiator.

## 21.1 Never lie about "lossless"

Only call a mode lossless when visual/data semantics justify that claim.

Structural PDF optimization may reduce size without changing rendered
content, but aggressive image recompression is lossy.

## 21.2 Target size

Target-size tools are optimization problems.

Do not promise exact output.

Implement bounded search and report actual result.

## 21.3 Preserve originals

Compression always writes a new output by default.

## 21.4 Before/after metrics

Show:

-   original size
-   output size
-   saved bytes
-   percentage reduction

------------------------------------------------------------------------

# 22. Hardware Acceleration

GPU is optional.

CPU path must always exist for supported core functionality.

For video/audio where FFmpeg supports hardware encoding, detect
capabilities rather than assuming:

-   NVIDIA NVENC
-   Intel Quick Sync
-   AMD-supported acceleration backend

Hardware acceleration must be selectable/fallback-safe.

If hardware encoding fails, offer or automatically use CPU fallback
according to product policy.

Never require CUDA for ByteCraft.

------------------------------------------------------------------------

# 23. Dependency Packaging

The end user must not need to install:

-   Rust
-   Cargo
-   Node.js
-   npm
-   development headers

For external runtime engines, decide whether each will be:

1.  bundled legally
2.  downloaded/installed through a controlled optional setup
3.  detected as a system dependency
4.  replaced with a Rust/native library

The preferred user experience is:

``` text
download ByteCraft
→ install
→ run
```

not:

``` text
install 8 developer dependencies
→ configure PATH
→ run ByteCraft
```

Packaging decisions must be documented per platform.

------------------------------------------------------------------------

# 24. Licensing

ByteCraft is intended to be open source.

Before choosing the final project license, audit all runtime and
redistributed dependencies.

Particular attention is required for:

-   FFmpeg build configuration/codecs
-   PDF engines
-   Ghostscript if ever considered
-   PDFium redistribution
-   LibreOffice
-   Pandoc
-   7z/RAR-related libraries
-   image codecs
-   fonts

Do not casually bundle a GPL/AGPL/proprietary component into an
Apache/MIT distribution without understanding obligations.

Maintain:

`docs/licenses.md`

and a third-party notices strategy.

------------------------------------------------------------------------

# 25. Four-Week Development Strategy

Total planned effort:

-   4 weeks
-   7 days/week
-   \~10 hours/day
-   \~280 hours of owner-directed AI-assisted development

This is aggressive.

The goal is not to write 70 independent codebases. Build shared engines
so multiple tools reuse validated primitives.

## Week 1 --- Foundation + PDF Core

Priorities:

-   environment discovery
-   repository/workspace
-   Tauri/Next.js skeleton
-   core types
-   tool registry
-   job scheduler
-   process runner
-   resource manager
-   file detection
-   PDF viewer foundation
-   core page manipulation tools
-   automated quality gates

## Week 2 --- PDF Completion + Images

Priorities:

-   remaining PDF organization
-   PDF compression/optimization
-   PDF conversions
-   PDF watermark/page numbering/overlays
-   PDF security/metadata
-   image engine
-   image conversion/compression
-   batch processing

PDF remains higher priority than hitting every secondary feature.

## Week 3 --- Media + Documents + Archives + Data

Priorities:

-   FFmpeg adapter
-   video tools
-   audio tools
-   LibreOffice adapter
-   Pandoc adapter
-   document conversion
-   archive engine
-   structured data
-   checksums

## Week 4 --- Reliability and Release

Priorities:

-   finish missing scoped tools
-   cross-module integration
-   corrupted-file handling
-   security testing
-   resource limits
-   Windows testing
-   Linux packaging
-   Windows packaging
-   performance fixes
-   documentation
-   release CI
-   third-party license audit
-   v0.1 beta release

If schedule slips, reduce secondary format breadth before reducing PDF
reliability.

------------------------------------------------------------------------

# 26. Development Workflow for Codex

For every task:

## Step 1 --- Inspect

Read:

-   this specification
-   `AGENTS.md`
-   relevant architecture docs
-   existing code
-   tests
-   dependency docs

Do not overwrite good existing architecture because a fresh
implementation is easier.

## Step 2 --- Plan

State:

-   files to change
-   interfaces affected
-   dependency additions
-   tests required
-   risks

For large changes, implement incrementally.

## Step 3 --- Implement

Requirements:

-   idiomatic Rust
-   typed interfaces
-   clear ownership
-   minimal cloning
-   no unnecessary `unsafe`
-   no panics for normal malformed user input
-   structured errors
-   tracing
-   cancellation where relevant

## Step 4 --- Test

Run the relevant tests.

Do not merely write tests.

## Step 5 --- Verify manually where necessary

Conversion tools require real output inspection/probing.

## Step 6 --- Report

Summarize:

-   what changed
-   tests run
-   results
-   known limitations
-   next recommended task

------------------------------------------------------------------------

# 27. Rules for Codex

These rules are mandatory unless the owner explicitly overrides them.

1.  **Never claim a feature works without testing it.**
2.  **Never fabricate command output.**
3.  **Never claim a dependency is installed without checking.**
4.  **Never silently change the frozen 70-tool scope.**
5.  **Never add runtime AI features in v0.1.**
6.  **Never use cloud processing for user files.**
7.  **Never send user files to third-party services.**
8.  **Never require a GPU.**
9.  **Never overwrite original user files by default.**
10. **Never use arbitrary shell commands built from user input.**
11. **Never trust file extensions alone.**
12. **Never use unbounded concurrency.**
13. **Never read huge files entirely into RAM without a documented
    reason.**
14. **Never expose document/archive passwords in logs.**
15. **Never mark tests as passed unless they actually ran
    successfully.**
16. **Never suppress Clippy/test failures just to proceed.**
17. **Never add a major dependency without explaining why.**
18. **Never bundle a dependency before checking redistribution/license
    implications.**
19. **Never invent support for a codec/format the actual packaged
    backend lacks.**
20. **Prefer reliability over adding feature #71.**

------------------------------------------------------------------------

# 28. Definition of a Finished Tool

A ByteCraft tool is "done" only when all applicable items are true:

-   [ ] registered with stable tool ID
-   [ ] input formats defined
-   [ ] output formats defined
-   [ ] options typed
-   [ ] input validation implemented
-   [ ] backend implementation complete
-   [ ] cancellation behavior considered
-   [ ] progress behavior implemented where measurable
-   [ ] structured errors
-   [ ] safe output naming
-   [ ] original preserved
-   [ ] output validated
-   [ ] unit tests
-   [ ] integration tests
-   [ ] normal fixtures tested
-   [ ] malformed input tested
-   [ ] unicode/spaces in paths tested
-   [ ] batch behavior tested if applicable
-   [ ] Linux tested
-   [ ] Windows tested before release
-   [ ] UI integrated
-   [ ] documentation written
-   [ ] known limitations documented

------------------------------------------------------------------------

# 29. v0.1 Release Acceptance Criteria

The beta should not ship merely because the UI shows 70 buttons.

Release when:

-   all core application quality gates pass
-   no known data-loss bug exists
-   originals are preserved by default
-   temp cleanup is reliable
-   cancellation does not leave uncontrolled child processes
-   common PDF operations are heavily tested
-   output validation exists
-   common image conversions work
-   common 1080p video conversion/compression works
-   common audio conversions work
-   Office conversion works on the packaged/tested setup
-   archive extraction security protections exist
-   Windows package installs/runs
-   Linux package installs/runs
-   required runtime dependencies are documented/bundled appropriately
-   README explains privacy/local processing
-   licenses/third-party notices are present
-   limitations are honest

------------------------------------------------------------------------

# 30. Success Criteria

ByteCraft v0.1 succeeds if a normal user can download it and reliably
perform common file tasks locally without understanding Rust, FFmpeg,
QPDF, codecs, or command-line syntax.

The strongest experience should be PDF.

Target product identity:

``` text
ByteCraft
│
├── PDF Studio              32 tools
├── Image Studio            10 tools
├── Video Studio             8 tools
├── Audio Studio             7 tools
├── Document Studio          5 tools
├── Archive Studio           5 tools
└── Data / Utilities         3 tools

TOTAL                       70 tools
```

The quality priority is:

``` text
Correctness
    ↓
Data safety
    ↓
Conversion fidelity
    ↓
Output validation
    ↓
Reliability
    ↓
Performance
    ↓
UX polish
    ↓
Additional format breadth
```

------------------------------------------------------------------------

# 31. First Assignment for Codex

When this document is first provided to Codex, do **not** immediately
attempt to implement all 70 tools.

Perform the following first:

1.  Inspect the Ubuntu development environment using the safe commands
    described in this specification.
2.  Create `docs/environment-report.md`.
3.  Check the existing repository if one already exists.
4.  If the repository is new, propose the concrete workspace structure.
5.  Create or update `AGENTS.md` with project-specific coding/testing
    rules.
6.  Create `docs/architecture.md`.
7.  Create `docs/tool-catalog.md` containing the exact 70-tool list and
    stable IDs.
8.  Create `docs/dependencies.md` with the dependency/capability matrix.
9.  Create `docs/security.md`.
10. Create `docs/testing.md`.
11. Create `docs/roadmap.md` mapping the 28-day sprint.
12. Identify licensing/redistribution risks before selecting native
    dependencies.
13. Present the proposed architecture and dependency choices for owner
    review.
14. Only after architecture review, begin the implementation foundation.

Do not spend the first day generating dozens of disconnected feature
files.

The first implementation milestone should establish:

-   Cargo workspace
-   shared error model
-   format model/detection
-   tool registry
-   job model
-   bounded scheduler
-   safe process runner
-   resource manager
-   temporary-file/output policy
-   Tauri bridge
-   minimal Next.js shell
-   test/CI quality gates

Then implement PDF tools incrementally on top of that foundation.

------------------------------------------------------------------------

# 32. Final Instruction to Codex

You are acting as a principal Rust systems engineer, desktop application
architect, security-minded file-processing engineer, and test engineer
for ByteCraft.

Be proactive about finding architectural mistakes, unsafe file handling,
licensing risks, packaging problems, and unrealistic format claims.

Do not optimize for producing the most code.

Optimize for producing a maintainable open-source application that real
people can trust with important local files.

When a requested capability cannot be implemented reliably within the
chosen dependency stack, say so clearly and propose the smallest
technically sound alternative.

**ByteCraft v0.1 target: 70 reliable tools, heavily focused on PDF,
running locally on Windows and Linux, with no runtime AI and no
mandatory cloud dependency.**
