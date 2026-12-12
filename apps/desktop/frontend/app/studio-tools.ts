export const groups = ["Organize", "Edit pages", "Optimize", "Convert", "Security"] as const;
export type Group = typeof groups[number];

export const tools = [
  { id: "remove-watermark", name: "Remove Watermark", description: "Remove separate watermark annotations or supported ByteCraft watermark layers.", group: "Edit pages" },
  { id: "batch", name: "Batch Processing", description: "Compress, watermark, or export several PDFs in one job.", group: "Organize" },
  { id: "compare", name: "Compare PDFs", description: "Review two versions side by side and find changed pages.", group: "Organize" },
  { id: "redact", name: "Permanent Redaction", description: "Remove selected areas and create a fresh PDF from the redacted pages.", group: "Security" },
  { id: "fill-sign", name: "Fill & Sign", description: "Fill PDF form fields and place a visible signature.", group: "Edit pages" },
  { id: "ocr", name: "Searchable PDF (OCR)", description: "Add selectable English or Bangla text to scanned pages.", group: "Convert" },
  { id: "metadata", name: "PDF Metadata Manager", description: "Inspect, update, or remove PDF document properties.", group: "Optimize" },
  { id: "unlock", name: "Unlock PDF", description: "Save an unencrypted copy using the current password.", group: "Security" },
  { id: "protect", name: "Protect PDF", description: "Encrypt a PDF and set permissions for readers.", group: "Security" },
  { id: "compress", name: "Compress PDF", description: "Reduce file size while preserving image quality.", group: "Optimize" },
  { id: "target", name: "Target-Size PDF Compression", description: "Fit a PDF to a size limit.", group: "Optimize" },
  { id: "optimize", name: "Optimize PDF", description: "Clean up structure and prepare PDFs for the web.", group: "Optimize" },
  { id: "merge", name: "Merge PDFs", description: "Combine documents in the order you choose.", group: "Organize" },
  { id: "split", name: "Split PDF", description: "Divide a document into separate files.", group: "Organize" },
  { id: "reorder", name: "Reorder pages", description: "Arrange pages visually or by page number.", group: "Organize" },
  { id: "extract", name: "Extract pages", description: "Save selected pages as a new document.", group: "Organize" },
  { id: "header-footer", name: "Header & Footer", description: "Add recurring text above and below selected pages.", group: "Edit pages" },
  { id: "page-numbers", name: "Add Page Numbers", description: "Number selected pages using a starting value and format.", group: "Edit pages" },
  { id: "image-watermark", name: "Add Image Watermark", description: "Repeat a logo or image across selected pages.", group: "Edit pages" },
  { id: "text-watermark", name: "Add Text Watermark", description: "Apply a text watermark to selected pages.", group: "Edit pages" },
  { id: "add-image", name: "Add Image to PDF", description: "Place a photo, logo, or visible signature on a PDF page.", group: "Edit pages" },
  { id: "add-text", name: "Add Text to PDF", description: "Place notes, names, and labels on a PDF page.", group: "Edit pages" },
  { id: "crop", name: "Crop PDF", description: "Trim the visible edges of selected pages.", group: "Edit pages" },
  { id: "resize", name: "Resize PDF Pages", description: "Set a standard or custom page size.", group: "Edit pages" },
  { id: "rotate", name: "Rotate pages", description: "Turn individual pages or the whole document.", group: "Edit pages" },
  { id: "remove", name: "Remove pages", description: "Save a copy with selected pages removed.", group: "Edit pages" },
  { id: "insert", name: "Insert pages", description: "Bring pages in from another PDF.", group: "Edit pages" },
  { id: "duplicate", name: "Duplicate pages", description: "Copy a page range to another position.", group: "Edit pages" },
  { id: "blank", name: "Insert blank pages", description: "Add blank sheets in a preset or custom size.", group: "Edit pages" },
  { id: "extract-images", name: "Extract PDF Images", description: "Save embedded pictures at their original resolution.", group: "Convert" },
  { id: "pdf-text", name: "PDF to Text", description: "Extract selectable text into a UTF-8 text file.", group: "Convert" },
  { id: "pdf-webp", name: "PDF to WebP", description: "Export page images with adjustable quality or lossless encoding.", group: "Convert" },
  { id: "pdf-png", name: "PDF to PNG", description: "Save crisp page images with an optional transparent background.", group: "Convert" },
  { id: "pdf-jpg", name: "PDF to JPG", description: "Save PDF pages as JPEG images.", group: "Convert" },
  { id: "office", name: "Office to PDF", description: "Convert Word documents, spreadsheets, and presentations.", group: "Convert" },
  { id: "document", name: "HTML, Markdown & Text to PDF", description: "Export documents with room for wide tables and charts.", group: "Convert" },
  { id: "images", name: "Images to PDF", description: "Arrange images and save them as one PDF.", group: "Convert" },
  { id: "reverse", name: "Reverse pages", description: "Flip the order of a document or range.", group: "Organize" },
] as const satisfies ReadonlyArray<{ id: string; name: string; description: string; group: Group }>;

export type StudioTool = typeof tools[number];
export type ToolId = StudioTool["id"];

export function acceptsFiles(id: ToolId, count: number, kind?: "gif" | "svg" | "image" | "pdf" | "document" | "office") {
  if (id === "images") return kind === "image" && count > 0;
  if (id === "document") return kind === "document" && count === 1;
  if (id === "office") return kind === "office" && count === 1;
  if (kind && kind !== "pdf") return false;
  if (id === "batch") return count >= 2 && count <= 32;
  if (id === "merge") return count >= 2;
  if (id === "insert" || id === "compare") return count === 2;
  return count === 1;
}

export function selectionHint(id: ToolId) {
  if (id === "office") return "Choose one Word document, spreadsheet, or presentation.";
  if (id === "document") return "Choose one HTML, Markdown, or TXT document.";
  if (id === "images") return "Choose JPEG, PNG, WebP, BMP, or TIFF images.";
  if (id === "batch") return "Choose 2 to 32 PDFs.";
  if (id === "merge") return "Choose two or more PDFs to combine.";
  if (id === "compare") return "Choose two PDFs and put the earlier version first.";
  if (id === "insert") return "Choose two PDFs. Place the destination document first.";
  return "Choose one PDF to get started.";
}
