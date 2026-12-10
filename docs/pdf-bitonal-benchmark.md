# Lossless compression of 1-bit PDF scans

Standard DEFLATE produced the smallest PDF for clean text and a form. Generic lossless JBIG2 saved 1,223 bytes on the noisy text fixture and 1,338 bytes on the halftone fixture versus DEFLATE. CCITT Group 4 produced the largest PDFs in this particular corpus. Select by measured output size if ByteCraft adds a 1-bit scan mode, and require a pixel match before accepting a candidate.

## Results

These are four generated 612 × 792 black-and-white scans. Each output embeds the same 1-bit image and page commands. Times are encoding medians over three trials. JBIG2 timing includes the encoder process startup. File sizes are for the complete single-page PDF.

| Scan | DEFLATE bytes / ms | CCITT Group 4 bytes / ms | Generic JBIG2 bytes / ms |
| --- | ---: | ---: | ---: |
| Clean text | 4,129 / 4.754 | 18,807 / 5.948 | 5,587 / 7.787 |
| Clean form | 1,300 / 2.438 | 2,976 / 2.963 | 1,490 / 8.679 |
| Noisy text | 12,181 / 45.996 | 29,416 / 8.126 | 10,958 / 9.756 |
| Dithered halftone | 18,275 / 6.107 | 141,594 / 30.299 | 16,937 / 13.691 |

QPDF 12.4.3 validated all 12 files. Poppler 24.02.0 decoded each embedded bitmap and Pillow compared every pixel with its source. JBIG2 used jbig2enc 0.28 in PDF-ready generic mode, which preserves the bitmap without symbol substitution. CCITT Group 4 used Pillow 12.2.0 with libtiff 4.7.1 and verified the TIFF bit order and photometric interpretation before embedding the strip. [jbig2enc generic-mode API](https://github.com/agl/jbig2enc/blob/master/src/jbig2enc.h) · [PDF filter reference](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.7old.pdf)

The fixtures are synthetic, and the timings are from one WSL2 machine. A shipping decision needs higher-resolution real scans, already compressed input streams, mixed-content documents, decoder compatibility tests, and a review of encoder distribution on Linux and Windows. The benchmark dependencies are development-only.

## Reproduce

Install Python 3 with Pillow, QPDF, Poppler's `pdfimages`, and the `jbig2` encoder. All fixture data is generated locally. The script prints stream sizes, PDF sizes, and timings as JSON.

```sh
python3 scripts/benchmark_bitonal_pdf.py "$(command -v qpdf)" "$(command -v jbig2)" "$(command -v pdfimages)"
```
