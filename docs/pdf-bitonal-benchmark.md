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

## Higher-resolution public-document samples

A follow-up measured both pages of the blank 2025 Form 1040 rendered to 1-bit at 300 DPI, and three existing 1-bit masks extracted from pages 8–10 of the 1959 National Bureau of Standards annual report. Poppler reports the original mask resolution as 350 PPI. All 15 candidate PDFs passed QPDF checks and decoded to identical bitmap bytes. The candidate PDFs normalize each raster to a standalone page for the comparison. They do not replace content in the source documents. [IRS Form 1040 archive](https://www.irs.gov/pub/irs-prior/f1040--2025.pdf) · [NBS annual report](https://nvlpubs.nist.gov/nistpubs/Legacy/MP/nbsmiscellaneouspub229.pdf)

| Sample | Pixels | DEFLATE bytes / ms | CCITT Group 4 bytes / ms | Generic JBIG2 bytes / ms |
| --- | --- | ---: | ---: | ---: |
| IRS page 1 | 2,550 × 3,300 | 189,334 / 168.919 | 621,061 / 91.991 | 177,200 / 75.652 |
| IRS page 2 | 2,550 × 3,300 | 163,687 / 129.781 | 687,795 / 89.888 | 181,510 / 79.060 |
| NBS page 8 mask | 2,664 × 4,408 | 81,470 / 114.562 | 44,435 / 27.324 | 32,077 / 89.144 |
| NBS page 9 mask | 2,744 × 4,408 | 152,619 / 179.604 | 85,333 / 38.300 | 58,546 / 102.037 |
| NBS page 10 mask | 2,648 × 4,404 | 162,528 / 222.320 | 91,015 / 47.202 | 63,493 / 100.468 |

Generic JBIG2 was smallest on four samples. CCITT Group 4 beat DEFLATE on the historic masks and encoded them faster than the other candidates. The historic PDF already uses JBIG2 for these masks, and its reported encoded mask sizes are smaller than the generic re-encodes. An optimizer should preserve the existing stream whenever it wins and try generic encoders primarily on eligible, less compact inputs. Shipping either encoder still requires Windows packaging and reader compatibility checks.

To reproduce with local copies of the linked PDFs, render the form and extract the existing masks. Then pass one `--scan` per 1-bit bitmap.

```sh
pdftoppm -r 300 -mono -f 1 -l 2 f1040--2025.pdf irs-300
pdfimages -f 8 -l 10 nbsmiscellaneouspub229.pdf nbs-native
python3 scripts/benchmark_bitonal_pdf.py "$(command -v qpdf)" "$(command -v jbig2)" "$(command -v pdfimages)" \
  --scan irs-300-1.pbm --scan irs-300-2.pbm \
  --scan nbs-native-002.pbm --scan nbs-native-005.pbm --scan nbs-native-008.pbm
```

Input SHA-256 values were `3d31c226df0d189ced80e039d01cf0f8820c1019681a0f0ca6264de277b7e982` for Form 1040 and `1419b5d5d19e9d9e254fcfd6b711f82ce7ec19ac2b493d615243330fc8c779b5` for the NBS report. The input documents are available from the linked publishers.
