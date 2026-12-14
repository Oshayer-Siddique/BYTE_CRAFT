# Install ByteCraft beta

ByteCraft processes your files on your own computer. It needs the Internet only while it installs.

## Windows 10 and 11 (64-bit)

1. [Download the Windows installer](https://github.com/Oshayer-Siddique/BYTE_CRAFT/releases/latest/download/ByteCraft-windows-x64-setup.exe).
2. Open `ByteCraft-windows-x64-setup.exe` from your Downloads folder.
3. If Windows shows **"Windows protected your PC"**, click **More info**, then **Run anyway**. The beta installer isn't code-signed yet, so Windows doesn't recognize it.
4. Click **Install**. The installer sets up ByteCraft for your user account, so it doesn't need administrator rights. It then downloads the PDF, audio and video engines, which takes a few minutes on a typical connection.
5. Open **ByteCraft** from the Start menu.

If the installer reports that some engines couldn't be downloaded, connect to the Internet and run the same installer again. It downloads only what's missing. ByteCraft shows the same advice if you open a tool whose engine isn't set up.

### Optional extras

Most tools work straight after installing. A few tools use free programs that you might already have:

| To use | Install |
| --- | --- |
| Word, Excel and PowerPoint conversion (DOC Studio and Office → PDF) | [LibreOffice](https://www.libreoffice.org/download/download-libreoffice/) |
| Searchable PDF (OCR) | [Tesseract](https://github.com/tesseract-ocr/tesseract/releases). Select Bengali language data if you need Bangla. |
| Markdown, HTML and SVG rendering | Microsoft Edge, which comes with Windows, or Google Chrome |

Restart ByteCraft after installing an extra.

### Uninstall

Open **Settings → Apps → Installed apps**, find **ByteCraft** and choose **Uninstall**. To also remove the downloaded engines, tick **Delete the application data** in the uninstaller.

## Ubuntu 24.04 (64-bit)

Open a terminal (**Ctrl+Alt+T**), paste this line with **Ctrl+Shift+V** and press **Enter**. Type your login password when asked. Nothing appears on screen while you type it:

```bash
cd /tmp && wget -O bytecraft.deb https://github.com/Oshayer-Siddique/BYTE_CRAFT/releases/latest/download/ByteCraft-ubuntu-24.04-amd64.deb && sudo apt install -y ./bytecraft.deb
```

To uninstall, run `sudo apt remove byte-craft`.

Launch ByteCraft from the applications menu. APT installs QPDF, FFmpeg, Poppler and the WebP tools, plus LibreOffice and Tesseract with English and Bangla data as recommended packages. Markdown PDF and SVG rendering require Chromium, Chrome or Edge. To add Chromium, run `sudo snap install chromium`.

Balanced, Strong and Custom PDF image recompression require QPDF 12.1 or newer. Ubuntu 24.04 supplies QPDF 11.9, which supports the app's lossless PDF tools. To use image recompression, install the [upstream Linux QPDF release](https://github.com/qpdf/qpdf/releases/tag/v12.4.3), keep its `bin` and `lib` directories together, and launch ByteCraft with that `bin` directory first on PATH.

## Verify downloads

Each release includes `SHA256SUMS.txt`. To check a download, compare its hash with that file:

```powershell
Get-FileHash -Algorithm SHA256 .\ByteCraft-windows-x64-setup.exe
```

```bash
sha256sum --ignore-missing --check SHA256SUMS.txt
```

## Engine sources

The Windows installer downloads pinned engine archives from their publishers and checks each against a fixed SHA-256 checksum before using it: [QPDF 12.4.3](https://github.com/qpdf/qpdf/releases/tag/v12.4.3), [Gyan FFmpeg 9.0.2 Essentials](https://github.com/GyanD/codexffmpeg/releases/tag/9.0.2), [Poppler for Windows 26.09.0](https://github.com/oschwartz10612/poppler-windows/releases/tag/v26.09.0-0) and [libwebp 1.6.0](https://developers.google.com/speed/webp/download). They are stored under `%LOCALAPPDATA%\ByteCraft\beta-engines`, and ByteCraft also detects compatible tools on PATH. The same setup is available as `setup-windows-engines.ps1` on the release page for manual or offline-prepared installs. The Ubuntu package uses engines from the Ubuntu repositories. The installers contain only the ByteCraft application.
