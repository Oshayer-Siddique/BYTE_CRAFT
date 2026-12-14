# ByteCraft

ByteCraft converts, compresses and organizes your files on your own computer. No account, no uploads.

## Download

### [⬇ Download ByteCraft for Windows](https://github.com/Oshayer-Siddique/BYTE_CRAFT/releases/latest/download/ByteCraft-windows-x64-setup.exe)

1. Click the link above. The installer downloads straight away.
2. Open `ByteCraft-windows-x64-setup.exe` from your Downloads folder.
3. If Windows shows **"Windows protected your PC"**, click **More info**, then **Run anyway**. This appears because the beta installer isn't signed yet.
4. Click **Install**. Stay connected to the Internet: the installer also downloads the PDF, audio and video engines, which takes a few minutes.
5. Open **ByteCraft** from the Start menu and drop a file into the window.

Windows 10 or 11 (64-bit) is required.

### Ubuntu 24.04: one command

Open a terminal (**Ctrl+Alt+T**), paste this line and press **Enter**. Type your password when asked.

```bash
cd /tmp && wget -O bytecraft.deb https://github.com/Oshayer-Siddique/BYTE_CRAFT/releases/latest/download/ByteCraft-ubuntu-24.04-amd64.deb && sudo apt install -y ./bytecraft.deb
```

It downloads the latest ByteCraft package and installs it with everything it needs. Then open **ByteCraft** from your applications menu.

The [installation guide](docs/install.md) covers optional extras, checksums and uninstalling.

## About

ByteCraft is a local desktop application for converting, compressing, and organizing files on Windows and Linux. The [master specification](ByteCraft_Codex_Master_Spec.md) and [project plan](docs/project-plan.md) describe the v0.1 scope and development status.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/pdf-studio-dark.png">
  <img src="docs/images/pdf-studio-light.png" alt="ByteCraft PDF Studio with its local document intake and tool library">
</picture>

## Desktop development

Install the Node and Rust versions declared in `.nvmrc` and `rust-toolchain.toml`. Install the [Tauri prerequisites for your platform](https://v2.tauri.app/start/prerequisites/).

```sh
cd apps/desktop
npm ci
npm run tauri -- dev
```

Run `npm run build` followed by `npm test` to verify the static export. Use `npm run tauri -- build --no-bundle` to build a native executable. PDF Studio shows the implemented tools. Open a tool to see its input requirements, or drop PDFs into the window to browse compatible operations. You can also browse with **Choose PDFs**. Use **Ctrl+K** to find a compatible tool and the star beside a tool to keep it in Favorites. A new drop replaces the current selection once all files pass PDF signature checks.

### Extended PDF Studio tools

- **Preview PDF → View → Continuous scroll** keeps the page number and thumbnails synchronized with scrolling. Under **Zoom**, choose **Fit width**. Use **Ctrl+F** to find selectable text, including OCR text. ByteCraft remembers the reading view and last page of recently opened PDFs.
- **Searchable PDF (OCR)** adds a searchable text layer to scanned pages using English, Bangla, or both. Install Tesseract and the matching language data. On Ubuntu install `tesseract-ocr tesseract-ocr-ben`. On Windows use the Tesseract release installer and select Bengali language data. Set `BYTECRAFT_TESSERACT` if the executable is in a custom folder. Poppler handles page rendering and text extraction. [Tesseract installation guide](https://tesseract-ocr.github.io/tessdoc/Installation.html)
- **Fill & Sign** supports existing text fields and simple checkboxes, and can place a visible drawn or uploaded signature.
- **Permanent Redaction** lets you draw boxes or enter precise rectangle coordinates. Review, jump to, or remove each mark before saving. The saved copy uses image-only pages and discards selectable text, forms, links, attachments, and source metadata.
- **Compare PDFs** shows two files side by side and lists changes by page position, using selectable text and a low-resolution visual check.
- **Batch Processing** applies lossless compression, a text watermark, or PNG export to 2–32 PDFs. It shows the current file and completed count, then publishes one folder with a numbered subfolder per input.
- **Remove Watermark** removes standard PDF watermark annotations and separate text or image layers added by current ByteCraft watermark tools. Flattened marks and watermarks from earlier ByteCraft builds may be part of the page content.

The placement workspace shows thumbnails, a page preview, and settings for text, images, signatures, and watermarks. Focus the preview and use arrow keys to move an item, or enter coordinates in the settings. Use **Preview layout** in HTML, Markdown & Text to PDF to check the rendered pages before exporting.


## Image Studio

Open **Image Studio** and choose or drop one JPEG, PNG, WebP, BMP, or TIFF image. Use **Convert** to change the file format, **Compress** for PNG optimization, JPEG, or WebP, and **Resize** for exact dimensions, proportional fit, centered fill, or percentage scaling. The preview shows the displayed orientation. JPEG fills transparency with white. The editor saves one still image and omits source metadata.

Lossy WebP uses the same local cwebp encoder as PDF Studio. Set `BYTECRAFT_CWEBP` if it is installed in a custom location. Compression saves a copy only when the verified output is smaller and reports the original size, output size, and savings. Use **Use saved image** to continue working with the result.

- **Target size** searches JPEG or WebP quality settings from a minimum chosen by the user. Optional resizing is applied when full-size candidates miss the target. The result shows the actual bytes and any shortfall.
- **Crop**, **Rotate & flip**, and **Watermark** offer local previews. Crop accepts pixel coordinates and common proportions. Watermarks accept one line of text or a local logo, with adjustable placement, width, and opacity.
- **Metadata** inspects supported EXIF, GPS, IPTC, XMP, and ICC blocks. The cleaned image is saved as a PNG with the displayed orientation applied.
- **SVG Converter** opens UTF-8 SVGs as isolated static images and exports PNG, JPEG, or WebP. External assets are blocked. Text watermarking and SVG rendering use local Chromium, Chrome, or Edge.
- **GIF Tools** creates an animation from 2–120 equally sized still images in the listed order, with frame timing and looping controls. It also exports all frames of a GIF into a new folder of numbered PNGs.

## Try PDF merging with a local QPDF installation

Pass the path to a trusted QPDF executable, a new output path, and the input PDFs in the desired order.

```sh
cargo run --locked -p bytecraft-core --example pdf_merge -- /usr/bin/qpdf merged.pdf first.pdf second.pdf
```

The example preserves source files and validates the resulting page count. Encrypted inputs are rejected in this first implementation. A merged PDF copies pages using QPDF's page-selection rules, which can affect document-level features such as bookmarks and signatures.

To try merge and extraction in the desktop workspace, set `BYTECRAFT_QPDF` to the absolute path of a trusted QPDF executable before running `npm run tauri -- dev`. On WSL, a user-local QPDF build may also require its library directory in `LD_LIBRARY_PATH`. Choose multiple PDFs to merge in the displayed order or one PDF to extract page ranges.

After a job, the results panel shows the local output path and file size. Compression also reports the original size and percentage saved. Choose **Open output** to open the file or result folder. For files, **Show in folder** opens the containing folder. Choose **Use saved PDF** to run another operation on an eligible PDF.

**Compress PDF** defaults to Lossless. Balanced and Strong try JPEG quality 85 and 55, and Custom accepts 1–100. The JPEG modes require QPDF 12.1 or later, preserve image dimensions, and can reduce image quality. ByteCraft compares the JPEG candidate with the lossless result and saves the smaller output only when it beats the original. Compression rejects encrypted PDFs and PDFs with signature markers.

## Verify the Windows PDF workspace

From an interactive Windows desktop session, build the debug executable with `npm run tauri -- build --debug --no-bundle` in `apps/desktop`. Then run this command from the repo root, using the path to your QPDF installation.

```powershell
node scripts/smoke_windows_pdf.mjs ./target/debug/bytecraft-desktop.exe 'C:\path\to\qpdf.exe'
```

The test launches its own ByteCraft window and a temporary WebView2 profile, drives the native dialogs, and validates compressed, extracted, and merged PDFs using generated fixtures.

For Split PDF, choose one PDF and either enter the number of pages per output file or enter explicit ranges. Choose the parent folder when prompted. ByteCraft publishes all parts together in a new `<source-name>-split` folder after validation. An existing folder with that name is preserved.

Choose one PDF to remove a set of pages, reorder the document by entering every page number once, or rotate selected pages or the whole document clockwise. The page editor writes a new PDF and blocks edits when it detects signature metadata. Reorder by entering page numbers or by dragging thumbnails. Choose **Preview PDF** to inspect a single document with a thumbnail strip, direct page entry, fit-to-page, and zoom. Arrow keys turn pages and Escape closes the reader. Previews work locally with PDFs up to 32 MiB and 1,000 pages. Explicit page-number ordering remains available for larger documents.

To duplicate pages, choose one PDF, enter the source ranges and an insertion position, and select **Duplicate selected pages**. To insert pages from another PDF, choose two PDFs and place the base document first. Enter source ranges or leave them blank to take all pages from the second PDF. Position 0 inserts before the first page.

In **Blank pages**, choose the reference page, before or after, and the number of new pages. The size selector includes A3, A4, A5, Letter, Legal, and custom dimensions in points. Portrait and landscape set the orientation. **Reverse all pages** flips the entire order. Enter a single range to reverse just that portion.

In **Crop PDF**, draw a rectangle on the page preview or enter margins in points. Apply the same margins to all pages or to specified ranges. Cropping hides content outside the visible page area. The hidden content remains in the saved PDF.

In **Resize PDF Pages**, choose A3, A4, A5, Letter, Legal, or custom dimensions in points. Apply them to all pages or a range. ByteCraft centers the new page on the old visible area and keeps the original content scale. A smaller page can hide content. A larger page can reveal previously cropped content.

In **Optimize PDF**, rewrite the PDF structure without changing image quality. **Fast Web View** enables progressive loading in compatible viewers and can increase file size. **Remove document metadata** clears the document information dictionary and the catalog-level XMP metadata. ByteCraft saves a verified copy and preserves the original.

In **Target-Size PDF Compression**, enter a size in KB or MB. ByteCraft tries lossless first. If you allow JPEG compression, it tries up to six settings from the original and uses the highest tested quality that fits. If none fit, it saves the smallest tested copy if that copy improves on the original, and reports the shortfall.

In **Images to PDF** under **Convert**, choose or drop JPEG, PNG, WebP, BMP, or TIFF images. Reorder them with the arrows in the source list. Choose paper size, orientation, and a uniform margin. **Fit whole image** shows the entire image. **Fill page area** centers and crops it to the available area. Each input contributes one page. TIFF and animated inputs use their first frame. Compatible JPEG files retain their encoded bytes. Other decoded images use lossless PDF streams and preserve supported transparency and sample depth.

A job accepts up to 128 images, with limits of 64 MiB per image, 16 megapixels and 16,384 pixels per edge, 512 MiB of input in total, and 1 GiB of output.

## Export HTML, Markdown, or text to PDF

Open **Convert → HTML, Markdown & Text to PDF**, choose one UTF-8 document, select A4 or US Letter, and click **Export PDF**. Markdown exports use portrait pages throughout. Wide tables stack their fields into records and oversized records repeat their heading when they continue. HTML exports can use larger pages for wide content. Markdown supports fenced Mermaid diagrams, and HTML supports static SVG and images. Export runs locally with QPDF and an installed Chromium, Chrome, or Edge browser. Set `BYTECRAFT_CHROMIUM` to the absolute executable path for a custom browser installation.

Place linked images beside the source document or in one of its subfolders. Remote assets and browser scripts in the source are blocked. Export script-driven charts as SVG or PNG first. If a table or chart still exceeds the maximum page area after layout, ByteCraft reports an error before saving the PDF.

## Add text, images, and visible signatures

In PDF Studio, open **Edit pages → Add Text to PDF** or **Add Image to PDF**. Choose a PDF and the page to edit. Enter your text, upload a PNG, JPEG, or WebP, or choose **Draw signature** and select **Use signature**. Click or drag to place the item on the preview. Use the position and rotation fields for finer adjustments, and **Undo position** to restore an earlier placement. Click **Save PDF copy** to save the edit. To place another item, select **Use saved PDF** and open the appropriate tool again.

A drawn signature is placed as a transparent image. Placement runs locally with QPDF and Chromium, Chrome, or Edge. These tools add new content in front of the page and preserve the source PDF.

## Export PDF pages as images

In PDF Studio, open **Convert → PDF to JPG**, **PDF to PNG**, or **PDF to WebP**. Enter the pages and resolution, then choose a parent folder. ByteCraft saves one image per selected page in a new folder named after the PDF and format. JPG supports adjustable quality. PNG and WebP let unpainted areas stay transparent. WebP also offers a lossless mode.

These tools use Poppler. On Linux, install `poppler-utils` and `webp`. On Windows, set `BYTECRAFT_POPPLER` to the absolute Poppler bin folder and `BYTECRAFT_CWEBP` to the absolute path of `cwebp.exe`. QPDF is also required.

**PDF to Text** extracts selectable UTF-8 text with optional page breaks. Scanned pages require OCR. **Extract PDF Images** saves embedded pictures at their original pixel dimensions. It keeps original JPEG data when possible and writes other images and separate masks as PNG.

## Convert Office documents to PDF

Choose **Convert → Office to PDF** and open a DOC, DOCX, XLS, XLSX, PPT, PPTX, ODT, ODS, or ODP file. ByteCraft uses installed LibreOffice to export the document’s print layout in a separate profile. Macros and automatic link updates are disabled. Available fonts, spreadsheet print areas, and Office compatibility affect the result.

For a custom LibreOffice installation, set `BYTECRAFT_SOFFICE` to the absolute path of `soffice` on Linux or `soffice.com` on Windows. Set `BYTECRAFT_QPDF` to validate the output. To run the Office conversion integration tests, also set `BYTECRAFT_POPPLER` to the folder containing `pdftotext`, then run `cargo test --locked -p bytecraft-core --test pdf_office -- --ignored`.

## Finish and secure a PDF

In **Edit pages**, use **Add Text Watermark**, **Add Image Watermark**, **Add Page Numbers**, or **Header & Footer**. Leave the page list blank to apply the settings to every page. In headers and footers, `{page}` inserts the current physical page number and `{pages}` inserts the document page count.

In **Security**, **Protect PDF** saves an AES-256 copy with separate opening and owner passwords. Printing, copying, and editing restrictions depend on the PDF reader. **Unlock PDF** saves an unencrypted copy after checking the supplied opening or owner password. Protection requires QPDF 11.7 or newer.

In **Optimize → PDF Metadata Manager**, review and edit the document title, author, subject, keywords, creator, producer, and dates. Clear a field to remove its value. Choose **Remove embedded XMP metadata** to remove the separate embedded record as well.
