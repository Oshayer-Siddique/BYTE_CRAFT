# ByteCraft development

These notes are for building ByteCraft from source and testing it. To install the app, see the [README](../README.md).

## Build and run

Install the Node and Rust versions declared in `.nvmrc` and `rust-toolchain.toml`. Install the [Tauri prerequisites for your platform](https://v2.tauri.app/start/prerequisites/).

```sh
cd apps/desktop
npm ci
npm run tauri -- dev
```

Run `npm run build` followed by `npm test` to verify the static export. Use `npm run tauri -- build --no-bundle` to build a native executable. PDF Studio shows the implemented tools. Open a tool to see its input requirements, or drop PDFs into the window to browse compatible operations. You can also browse with **Choose PDFs**. Use **Ctrl+K** to find a compatible tool and the star beside a tool to keep it in Favorites. A new drop replaces the current selection once all files pass PDF signature checks.

## Custom engine locations

ByteCraft finds its engines automatically: the Windows installer puts them in `%LOCALAPPDATA%\ByteCraft\beta-engines`, and Ubuntu installs them with APT. It also looks on PATH. To use a specific executable, set one of these variables to an absolute path before starting ByteCraft:

| Variable | Points to |
| --- | --- |
| `BYTECRAFT_QPDF` | `qpdf` executable |
| `BYTECRAFT_FFMPEG`, `BYTECRAFT_FFPROBE` | `ffmpeg` and `ffprobe` executables |
| `BYTECRAFT_POPPLER` | Folder that contains `pdftocairo`, `pdftotext` and `pdfimages` |
| `BYTECRAFT_CWEBP` | `cwebp` executable |
| `BYTECRAFT_SOFFICE` | `soffice` on Linux or `soffice.com` on Windows |
| `BYTECRAFT_TESSERACT` | `tesseract` executable |
| `BYTECRAFT_CHROMIUM` | Chromium, Chrome or Edge executable |

## Try PDF merging with a local QPDF installation

Pass the path to a trusted QPDF executable, a new output path, and the input PDFs in the desired order.

```sh
cargo run --locked -p bytecraft-core --example pdf_merge -- /usr/bin/qpdf merged.pdf first.pdf second.pdf
```

The example preserves source files and validates the resulting page count. Encrypted inputs are rejected in this first implementation. A merged PDF copies pages using QPDF's page-selection rules, which can affect document-level features such as bookmarks and signatures.

To try merge and extraction in the desktop workspace, set `BYTECRAFT_QPDF` to the absolute path of a trusted QPDF executable before running `npm run tauri -- dev`. On WSL, a user-local QPDF build may also require its library directory in `LD_LIBRARY_PATH`. Choose multiple PDFs to merge in the displayed order or one PDF to extract page ranges.

## Verify the Windows PDF workspace

From an interactive Windows desktop session, build the debug executable with `npm run tauri -- build --debug --no-bundle` in `apps/desktop`. Then run this command from the repo root, using the path to your QPDF installation.

```powershell
node scripts/smoke_windows_pdf.mjs ./target/debug/bytecraft-desktop.exe 'C:\path\to\qpdf.exe'
```

The test launches its own ByteCraft window and a temporary WebView2 profile, drives the native dialogs, and validates compressed, extracted, and merged PDFs using generated fixtures.

## Office conversion tests

For a custom LibreOffice installation, set `BYTECRAFT_SOFFICE` to the absolute path of `soffice` on Linux or `soffice.com` on Windows. Set `BYTECRAFT_QPDF` to validate the output. To run the Office conversion integration tests, also set `BYTECRAFT_POPPLER` to the folder containing `pdftotext`, then run `cargo test --locked -p bytecraft-core --test pdf_office -- --ignored`.

