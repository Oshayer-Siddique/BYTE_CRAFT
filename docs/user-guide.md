# ByteCraft user guide

This guide explains each tool in detail. For installation, see the [README](../README.md) or the [installation guide](install.md).

Every tool saves a **new file** and leaves the original untouched. After a job, the results panel shows where the file was saved and its size. Choose **Open output** to open it, **Show in folder** to find it, or **Use saved PDF** / **Use saved image** to keep working on the result.

## PDF Studio

Drop PDFs into the window or click **Choose PDFs**, then pick a tool. Press **Ctrl+K** to search for a tool, and click the star beside a tool to keep it in **Favorites**.

Compression also reports the original size and the percentage saved.

**Compress PDF** defaults to Lossless. Balanced and Strong try JPEG quality 85 and 55, and Custom accepts 1–100. The JPEG modes require QPDF 12.1 or later, preserve image dimensions, and can reduce image quality. ByteCraft compares the JPEG candidate with the lossless result and saves the smaller output only when it beats the original. Compression rejects encrypted PDFs and PDFs with signature markers.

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

### Reading and extra tools

- **Preview PDF → View → Continuous scroll** keeps the page number and thumbnails synchronized with scrolling. Under **Zoom**, choose **Fit width**. Use **Ctrl+F** to find selectable text, including OCR text. ByteCraft remembers the reading view and last page of recently opened PDFs.
- **Searchable PDF (OCR)** adds a searchable text layer to scanned pages using English, Bangla, or both. Install Tesseract and the matching language data. On Ubuntu install `tesseract-ocr tesseract-ocr-ben`. On Windows use the Tesseract release installer and select Bengali language data. Poppler handles page rendering and text extraction. [Tesseract installation guide](https://tesseract-ocr.github.io/tessdoc/Installation.html)
- **Fill & Sign** supports existing text fields and simple checkboxes, and can place a visible drawn or uploaded signature.
- **Permanent Redaction** lets you draw boxes or enter precise rectangle coordinates. Review, jump to, or remove each mark before saving. The saved copy uses image-only pages and discards selectable text, forms, links, attachments, and source metadata.
- **Compare PDFs** shows two files side by side and lists changes by page position, using selectable text and a low-resolution visual check.
- **Batch Processing** applies lossless compression, a text watermark, or PNG export to 2–32 PDFs. It shows the current file and completed count, then publishes one folder with a numbered subfolder per input.
- **Remove Watermark** removes standard PDF watermark annotations and separate text or image layers added by current ByteCraft watermark tools. Flattened marks and watermarks from earlier ByteCraft builds may be part of the page content.

The placement workspace shows thumbnails, a page preview, and settings for text, images, signatures, and watermarks. Focus the preview and use arrow keys to move an item, or enter coordinates in the settings. Use **Preview layout** in HTML, Markdown & Text to PDF to check the rendered pages before exporting.

### Export HTML, Markdown, or text to PDF

Open **Convert → HTML, Markdown & Text to PDF**, choose one UTF-8 document, select A4 or US Letter, and click **Export PDF**. Markdown exports use portrait pages throughout. Wide tables stack their fields into records and oversized records repeat their heading when they continue. HTML exports can use larger pages for wide content. Markdown supports fenced Mermaid diagrams, and HTML supports static SVG and images. Export runs locally with QPDF and an installed Chromium, Chrome, or Edge browser.

Place linked images beside the source document or in one of its subfolders. Remote assets and browser scripts in the source are blocked. Export script-driven charts as SVG or PNG first. If a table or chart still exceeds the maximum page area after layout, ByteCraft reports an error before saving the PDF.

### Add text, images, and visible signatures

In PDF Studio, open **Edit pages → Add Text to PDF** or **Add Image to PDF**. Choose a PDF and the page to edit. Enter your text, upload a PNG, JPEG, or WebP, or choose **Draw signature** and select **Use signature**. Click or drag to place the item on the preview. Use the position and rotation fields for finer adjustments, and **Undo position** to restore an earlier placement. Click **Save PDF copy** to save the edit. To place another item, select **Use saved PDF** and open the appropriate tool again.

A drawn signature is placed as a transparent image. Placement runs locally with QPDF and Chromium, Chrome, or Edge. These tools add new content in front of the page and preserve the source PDF.

### Export PDF pages as images

In PDF Studio, open **Convert → PDF to JPG**, **PDF to PNG**, or **PDF to WebP**. Enter the pages and resolution, then choose a parent folder. ByteCraft saves one image per selected page in a new folder named after the PDF and format. JPG supports adjustable quality. PNG and WebP let unpainted areas stay transparent. WebP also offers a lossless mode.

**PDF to Text** extracts selectable UTF-8 text with optional page breaks. Scanned pages require OCR. **Extract PDF Images** saves embedded pictures at their original pixel dimensions. It keeps original JPEG data when possible and writes other images and separate masks as PNG.

### Convert Office documents to PDF

Choose **Convert → Office to PDF** and open a DOC, DOCX, XLS, XLSX, PPT, PPTX, ODT, ODS, or ODP file. ByteCraft uses installed LibreOffice to export the document’s print layout in a separate profile. Macros and automatic link updates are disabled. Available fonts, spreadsheet print areas, and Office compatibility affect the result. If you have LibreOffice installed in an unusual location, see the [development notes](development.md).

### Finish and secure a PDF

In **Edit pages**, use **Add Text Watermark**, **Add Image Watermark**, **Add Page Numbers**, or **Header & Footer**. Leave the page list blank to apply the settings to every page. In headers and footers, `{page}` inserts the current physical page number and `{pages}` inserts the document page count.

In **Security**, **Protect PDF** saves an AES-256 copy with separate opening and owner passwords. Printing, copying, and editing restrictions depend on the PDF reader. **Unlock PDF** saves an unencrypted copy after checking the supplied opening or owner password. Protection requires QPDF 11.7 or newer.

In **Optimize → PDF Metadata Manager**, review and edit the document title, author, subject, keywords, creator, producer, and dates. Clear a field to remove its value. Choose **Remove embedded XMP metadata** to remove the separate embedded record as well.

## Image Studio

Open **Image Studio** and choose or drop one JPEG, PNG, WebP, BMP, or TIFF image. Use **Convert** to change the file format, **Compress** for PNG optimization, JPEG, or WebP, and **Resize** for exact dimensions, proportional fit, centered fill, or percentage scaling. The preview shows the displayed orientation. JPEG fills transparency with white. The editor saves one still image and omits source metadata.

Compression saves a copy only when the verified output is smaller and reports the original size, output size, and savings. Use **Use saved image** to continue working with the result.

- **Target size** searches JPEG or WebP quality settings from a minimum chosen by the user. Optional resizing is applied when full-size candidates miss the target. The result shows the actual bytes and any shortfall.
- **Crop**, **Rotate & flip**, and **Watermark** offer local previews. Crop accepts pixel coordinates and common proportions. Watermarks accept one line of text or a local logo, with adjustable placement, width, and opacity.
- **Metadata** inspects supported EXIF, GPS, IPTC, XMP, and ICC blocks. The cleaned image is saved as a PNG with the displayed orientation applied.
- **SVG Converter** opens UTF-8 SVGs as isolated static images and exports PNG, JPEG, or WebP. External assets are blocked. Text watermarking and SVG rendering use local Chromium, Chrome, or Edge.
- **GIF Tools** creates an animation from 2–120 equally sized still images in the listed order, with frame timing and looping controls. It also exports all frames of a GIF into a new folder of numbered PNGs.

## Video Studio

Choose or drop a video, then pick a task. The workspace plays the video with a scrubber and trim handles.

- **Convert** between MP4, MKV, MOV, WebM and AVI. ByteCraft copies streams without re-encoding when the target format allows it, or re-encodes when you choose.
- **Compress** recommends a route from the video's own stream sizes. **Maximum Lossless** keeps every frame identical and keeps the original if no smaller copy is possible. The quality, bitrate, resolution and frame-rate controls re-encode as H.264 or HEVC. **Preview** encodes a short sample so you can compare it with the source side by side and see the estimated final size.
- **Target size** compresses toward a size you enter and reports the size it achieved.
- **Trim** cuts accurately, or instantly at keyframes. **Merge** joins clips in the order you choose.
- **Extract audio** saves a track as M4A, MP3, WAV, FLAC or Opus. **Video to GIF** makes a short GIF from a selected range. **Frames** saves a PNG frame, a thumbnail or a short sequence.

Long jobs show the current phase, progress and remaining time. Video tools currently support standard dynamic range (SDR) video.

## Audio Studio

Choose or drop an audio file. The workspace shows a zoomable waveform with playback and trim handles.

- **Convert** between MP3, WAV, FLAC, AAC, M4A, Ogg Vorbis, Opus and AIFF.
- **Compress** with bitrate, sample-rate and channel settings. Lossless FLAC compression checks that the decoded audio is identical before saving. **Compare** plays the original and the compressed sample so you can switch between them.
- **Trim** to an exact range, with optional fades and silence trimming that you review before saving. **Merge** joins 2–8 clips in order.
- **Normalize volume** to a loudness target. **Change speed** from 0.5× to 2× without changing pitch.
- **Edit tags** and add, replace or remove cover art in MP3, M4A and FLAC files.

## DOC Studio

DOC Studio converts documents using LibreOffice, which you install separately (see the [installation guide](install.md)).

- **Word documents**, **spreadsheets** and **presentations** convert between Microsoft Office, OpenDocument and PDF formats. For CSV and TSV exports you can choose the worksheet.
- **Markdown** converts to HTML, plain text or Word (DOCX). **HTML and text** files convert as well.

Macros and automatic link updates are disabled during conversion.

## Archive Studio

- **Create** ZIP, 7Z, TAR or compressed TAR archives from your files.
- **Extract** one archive, or up to 32 at once with a result for each.
- **Convert** an archive to another format.
- **Protect** ZIP and 7Z archives with an AES-256 password.
- **Inspect** an archive's contents and integrity without extracting it. Filter entries by path, preview text and image files, and add, remove or rename entries in an unencrypted ZIP by saving a new copy.

## Data Studio

- **Checksums** calculates and verifies file hashes.
- **CSV / TSV / JSON** converts tables between these formats.
- **Structured data** converts between JSON, YAML, TOML and XML, and explains how values map between formats.

## Jobs

The **Jobs** workspace runs the same operation on up to 32 files one after another, with a result for each file. Save settings you use often as **presets**. ByteCraft keeps a list of up to 50 recent jobs on your computer, which you can switch off or clear.

