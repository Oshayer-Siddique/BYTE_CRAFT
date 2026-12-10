# PDF lossless compression benchmark

Zopfli produced smaller outputs than standard DEFLATE on all four generated fixtures, saving 90 to 10,608 additional bytes. It took roughly 45 to 134 times as long. Keep standard DEFLATE as the desktop default and defer a Maximum Lossless preset until a broader document corpus shows enough absolute savings to justify the cost.

## Measured results

The benchmark ran on the Ubuntu WSL2 development machine using the same QPDF 12.4.3 build for both encoders. Both used identical structural options, including object streams, Flate recompression, and deterministic IDs. Timings are medians of three runs. RSS is the greatest process peak across those runs.

| Generated fixture | Original bytes | zlib bytes | Zopfli bytes | zlib time | Zopfli time | zlib peak RSS | Zopfli peak RSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Text and vectors | 6,375 | 1,585 | 1,470 | 3.8 ms | 365.3 ms | 7,000 KiB | 7,936 KiB |
| Bitonal scan | 1,265 | 1,262 | 1,172 | 8.0 ms | 1,074.8 ms | 7,136 KiB | 9,452 KiB |
| Color scan | 1,178,445 | 1,178,528 | 1,167,920 | 64.5 ms | 2,930.3 ms | 9,988 KiB | 59,660 KiB |
| Already deflated | 1,585 | 1,585 | 1,470 | 7.7 ms | 416.4 ms | 6,992 KiB | 7,888 KiB |

Every candidate passed QPDF structural checks and matched its source's page count and ordered hashes of decoded page contents and image streams. The standard DEFLATE color candidate was larger than its input, so ByteCraft's current publication policy would discard it.

These synthetic, single-page fixtures establish a repeatable baseline. They omit large multipage PDFs, real scanner noise, existing JPEG and JBIG2 images, PDF/A conformance checks, and rendering comparisons across readers. For scan-heavy documents, benchmark image-specific lossless methods next, including CCITT Group 4 and lossless JBIG2 for 1-bit scans.

## Reproduce on Linux

Build QPDF 12.4.3 with CMake's `-DZOPFLI=ON` and libzopfli development files. The benchmark used Ubuntu's libzopfli 1.0.3 and system zlib. The official QPDF Linux x86-64 binary checked for this work did not have Zopfli support. The harness forces Zopfli and stops if the selected executable cannot provide it. [QPDF build instructions](https://qpdf.readthedocs.io/en/stable/installation.html)

```sh
python3 scripts/benchmark_pdf_compression.py /absolute/path/to/zopfli-enabled/qpdf
```

The script generates all inputs under a temporary directory, requires Python 3 and GNU time, and prints a JSON report. It does not read user documents.
