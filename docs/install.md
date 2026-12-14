# Install ByteCraft beta

Download the installer for your system and `SHA256SUMS.txt` from the [beta release](https://github.com/Oshayer-Siddique/BYTE_CRAFT/releases/tag/v0.1.0-beta.1). ByteCraft processes files locally. Installing dependencies can require Internet access.

## Windows x64

1. Download and run `ByteCraft-windows-x64-setup.exe`. It installs ByteCraft for the current user.
2. For PDF, audio, and video processing, download `setup-windows-engines.ps1` from the same release. Compare the files' SHA-256 hashes with the release checksums before running either file.

   ```powershell
   Get-FileHash -Algorithm SHA256 ./ByteCraft-windows-x64-setup.exe, ./setup-windows-engines.ps1
   powershell -NoProfile -ExecutionPolicy Bypass -File ./setup-windows-engines.ps1
   ```

3. Launch ByteCraft from the Start menu. The setup script downloads and verifies QPDF 12.4.3, FFmpeg 9.0.2 Essentials, Poppler 26.09.0, and WebP tools 1.6.0 from their publishers. It installs these tools under `%LOCALAPPDATA%\ByteCraft\beta-engines`. ByteCraft also detects compatible tools installed on PATH.

The beta installer is unsigned. Office document conversion uses an installed [LibreOffice](https://www.libreoffice.org/download/download-libreoffice/). Markdown PDF and SVG rendering require Microsoft Edge or Google Chrome. Searchable PDF uses an installed [Tesseract](https://tesseract-ocr.github.io/tessdoc/Installation.html) with English and Bengali language data selected as needed. Uninstall ByteCraft from Settings. Its separately installed engine files can be removed by deleting the `beta-engines` directory after closing ByteCraft.

## Ubuntu 24.04 x64

```bash
sha256sum --ignore-missing --check SHA256SUMS.txt
sudo apt install ./ByteCraft-ubuntu-24.04-amd64.deb
```

Launch ByteCraft from the applications menu. APT resolves the packaged dependencies, including QPDF, FFmpeg, Poppler, and WebP tools. Office conversion and OCR use recommended distribution packages. Markdown PDF and SVG rendering require Chromium, Chrome, or Edge.

Balanced, Strong and Custom PDF image recompression require QPDF 12.1 or newer. Ubuntu 24.04 supplies QPDF 11.9, which supports the app's lossless PDF tools. To use image recompression, install the [upstream Linux QPDF release](https://github.com/qpdf/qpdf/releases/tag/v12.4.3), keep its `bin` and `lib` directories together, and launch ByteCraft with that `bin` directory first on PATH.

## Engine sources

The Windows setup script obtains engines from [QPDF](https://github.com/qpdf/qpdf/releases/tag/v12.4.3), [Gyan FFmpeg builds](https://github.com/GyanD/codexffmpeg/releases/tag/9.0.2), [Poppler for Windows](https://github.com/oschwartz10612/poppler-windows/releases/tag/v26.09.0-0), and [libwebp](https://developers.google.com/speed/webp/download). The Ubuntu package uses engines from the Ubuntu repositories. The installers contain the ByteCraft application.
