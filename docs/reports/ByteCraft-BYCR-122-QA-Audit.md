# ByteCraft end-to-end and performance audit

Tested branch `BYCR-122` at commit `d8660a7` on Windows and in an Ubuntu 24.04 test environment. Native smoke tests used synthetic files and checked generated outputs. Performance measurements describe the tested fixtures and machines. The audit left the application source and configuration unchanged.

## Findings in priority order

| Priority | Finding | Evidence and next step |
| --- | --- | --- |
| 1 | Wide Markdown tables can lose row context across portrait pages | On both platforms, a 14-column table with 85 rows produced 36 portrait pages and retained all 1,190 cells. Thirty rows crossed a page boundary. The existing verifier failed on row 03, which spans pages 1 and 2. The same fixture’s Mermaid chart retained all 11 labels on a single page. The renderer appends fields directly to the table container. Wrap each record as a unit, keep records that fit on one page together, and repeat the row heading when a record exceeds a full page. [Renderer](crates/bytecraft-core/src/pdf/document/layout.js#L138) · [Verifier](apps/desktop/scripts/check-document-pdf.mjs#L39) |
| 2 | Side-by-side video preview performs most of the work after the sample is encoded | A five-second sample took 13.48 and 29.38 seconds in two Ubuntu release-core runs. Generating the two preview clips accounted for approximately 88% and 84% of those runs. An Ubuntu desktop run took 37.83 seconds. The code encodes two lossless VP9 proxies in sequence and reads both into memory. Benchmark a faster synchronized preview path, benchmark any preview-quality tradeoff, and keep final output settings unchanged. [Comparison code](crates/bytecraft-core/src/video/comparison.rs#L97) |
| 3 | Maximum lossless audio runs three complete encode and verification passes | On one 120-second, 24-bit stereo recording, level 12 saved 430,560 bytes (3.25%) beyond level 8 and took a median 31.19 seconds to encode versus 13.09 seconds in the three-run encoder benchmark. Every decoded output matched the source samples. Offer level 8 as the faster lossless choice and keep the maximum search available. For maximum compression, evaluate verifying candidates in size order with a fallback so the published result keeps the sample-equality guarantee. [Audio code](crates/bytecraft-core/src/video/audio_studio.rs#L854) |
| 4 | PDF Reader has a noticeable memory peak on image-heavy files | Ubuntu process-tree PSS peaked at 344.04 MiB for a 9.73 MB, 40-page PDF. One optimization to profile is passing a local file-backed preview to PDF.js. Another is sizing pages on demand for Fit Width. The current code reads the entire input before returning it via Tauri and Fit Width measures every page. [Preview IPC](apps/desktop/src-tauri/src/pdf_jobs.rs#L1271) · [Reader](apps/desktop/frontend/app/pdf-reader.tsx#L76) |
| 5 | Engine availability and installation size vary by platform | The Ubuntu test environment supplied QPDF 11.9. PDF image recompression requires 12.1 or newer. Windows had 12.4.3. The Windows verification workflow also leaves the LibreOffice path unset for an ignored DOC Studio test that reads it. The existing Windows installation is roughly 408 MiB, of which FFmpeg and FFprobe account for about 201 MiB. Verify pinned engines in clean installs on both platforms and measure smaller FFmpeg builds against the supported formats. [PDF requirement](crates/bytecraft-core/src/pdf/compression.rs#L202) · [CI](.github/workflows/verify.yml#L141) · [DOC test](crates/bytecraft-core/tests/doc_studio.rs#L46) |
| 6 | Data Studio can reject an output extension after the save dialog closes | The save dialog permits a filename ending in `.json` while CSV is the selected output, then validation rejects it. After selecting JSON, the conversion passed. Suggest the selected extension in the native dialog and keep validation at publication. [Save dialog](apps/desktop/src-tauri/src/data_jobs.rs#L200) · [Validation](crates/bytecraft-core/src/data.rs#L99) |

## Memory

| Measurement | Result |
| --- | --- |
| Ubuntu PDF Reader and WebKit processes, 12 open/close cycles | 178.38 MiB PSS before the first open, 344.04 MiB peak, and 200.24 MiB after the last close and eight seconds idle. Three processes throughout. |
| Windows PDF Reader and WebView2 processes, 24 open/close cycles | 184.20 MiB private committed memory at baseline, 339.97 MiB highest sample, and 218.25 MiB eight seconds after the last close. The immediate post-close readings drifted upward from 266.64 MiB after the first close to 290.25 MiB after the last close before dropping at idle. Seven processes throughout. The renderer’s JavaScript heap after garbage collection ended at 4.68 MiB with one live document. |
| Ubuntu release core, repeated image conversion | Eight 16-megapixel PNG-to-JPEG jobs. Peak process-tree PSS was 97.9 MiB. Between jobs it was about 6–9 MiB. |
| Ubuntu release core, repeated audio comparison | Eight comparisons. Peak process-tree PSS was 34.1 MiB. Between jobs it was about 3–6 MiB. |
| Ubuntu release core, repeated Office export | Three Markdown-to-DOCX conversions took about 5.2 seconds each. Peak process-tree PSS including LibreOffice was 216.9 MiB, returning to 4.1 MiB between jobs. |

The repeated workloads showed no sustained growth that establishes a leak. Both readers retained some memory above baseline after a brief idle period. Windows private committed memory and Linux PSS measure different things. Longer mixed-job sessions, concurrent large batches, and attribution of the retained native memory need dedicated soak coverage. The accessibility driver timed out on a heavier Ubuntu reader fixture, so the reader results apply to the completed 40-page fixture.

## Verification

Representative native workflows passed across all seven studios and Jobs on both platforms. The stricter Markdown PDF page-layout check failed as detailed above.

| Area | Examples exercised |
| --- | --- |
| PDF Studio | File intake, previews and PDF operations including compression |
| Image Studio | Conversion, resize and compression with checked files |
| Archive Studio | Archive preview, ZIP editing and mixed-result batch extraction |
| Data Studio | Structured conversion, CSV table conversion and SHA-256 verification |
| Video Studio | Synchronized comparison playback, trimming and target-size compression |
| Audio Studio | Waveform tooling, export and lossless sample verification |
| DOC Studio | Document workflow and Markdown PDF with portrait pages |
| Jobs | Batch results, file details and recent history |

Frontend lint, production build, TypeScript and the frontend smoke test passed. Rust formatting and strict workspace Clippy passed in the Linux build environment. Rust tests passed on both platforms. Ubuntu passed 94 tests (92 core and 2 desktop) and Windows passed 93 tests (91 core and 2 desktop), including engine-dependent tests normally ignored. Windows passed the Office-to-PDF test covering nine formats in 115.88 seconds, including fixture creation and text extraction.

These checks sample native workflows from the 70-tool catalog. They leave clean installers, every format and option combination, and longer stress testing open. The audited Windows app was installed in a staging directory. Ubuntu tests used the distribution engines and additional locally provisioned dependencies.

## Local evidence

- [Ubuntu core tests](/tmp/bycr122-audit-linux-core.log), [Ubuntu desktop unit tests](/tmp/bycr122-audit-linux-desktop-unit.log), and [Windows Rust tests](/tmp/bycr122-audit-windows-core.log)
- [Ubuntu native smoke tests](/tmp/bycr122-audit-linux-desktop.log), [Data and Video reruns](/tmp/bycr122-audit-linux-retry.log), and [Jobs rerun](/tmp/bycr122-audit-linux-jobs-final.log)
- [Windows native smoke tests](/tmp/bycr122-audit-windows-desktop.log), [PDF rerun](/tmp/bycr122-audit-windows-retry.log), and [Data rerun](/tmp/bycr122-audit-windows-data-final.log)
- [Ubuntu Markdown PDF text](/tmp/bycr122-audit-linux-portrait.txt) and [Windows Markdown PDF text](/tmp/bycr122-audit-portrait-text.txt)
- [Ubuntu reader memory](/tmp/bycr122-audit-reader-memory2.log), [Windows reader memory](/tmp/bycr122-audit-windows-reader-native-memory.log), [Ubuntu core performance](/tmp/bycr122-audit-profile.log), and [FLAC encoder benchmark](/tmp/bycr122-audit-flac-benchmark.log)
