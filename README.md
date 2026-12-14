# ByteCraft

ByteCraft is a free desktop app for working with your files: convert, compress, edit and organize PDFs, images, videos, audio, documents, archives and data files.

Everything happens **on your own computer**. You don't need an account, and your files are never uploaded. ByteCraft always saves a **new file** and never changes your original.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/pdf-studio-dark.png">
  <img src="docs/images/pdf-studio-light.png" alt="ByteCraft PDF Studio with its file drop area and tool library">
</picture>

## Install on Windows (10 or 11, 64-bit)

### [⬇ Download ByteCraft for Windows](https://github.com/Oshayer-Siddique/BYTE_CRAFT/releases/latest/download/ByteCraft-windows-x64-setup.exe)

1. Click the link above. The installer starts downloading straight away.
2. Open `ByteCraft-windows-x64-setup.exe` from your **Downloads** folder.
3. If Windows shows **"Windows protected your PC"**, click **More info**, then **Run anyway**. This appears because the beta installer isn't signed yet.
4. Click **Install**. Stay connected to the Internet: the installer also downloads the PDF, audio and video engines, which takes a few minutes.
5. Open **ByteCraft** from the Start menu.

## Install on Ubuntu (24.04, 64-bit) with one command

1. Open a terminal: press **Ctrl + Alt + T**.
2. Copy this whole line, paste it into the terminal with **Ctrl + Shift + V**, and press **Enter**:

   ```bash
   cd /tmp && wget -O bytecraft.deb https://github.com/Oshayer-Siddique/BYTE_CRAFT/releases/latest/download/ByteCraft-ubuntu-24.04-amd64.deb && sudo apt install -y ./bytecraft.deb
   ```

3. When asked for your password, type your computer login password and press **Enter**. Nothing appears on screen while you type. That's normal.
4. Wait until the terminal shows the prompt again. The command downloads ByteCraft and installs it together with everything it needs, including the PDF, audio and video engines, LibreOffice for Office files, and Tesseract for OCR.
5. Open **ByteCraft** from your applications menu: press the **Super** (Windows) key and type `ByteCraft`.

To convert Markdown or HTML to PDF, or to convert SVG images, ByteCraft also needs the Chromium browser. Install it with `sudo snap install chromium` if you don't already have Chromium or Chrome.

## How to use ByteCraft

1. Open ByteCraft and choose a **Studio** for your kind of file, such as **PDF Studio** or **Image Studio**.
2. **Drop your file** into the window, or click the choose button to browse for it.
3. Pick a **tool**. ByteCraft shows only the tools that work with your file. In PDF Studio, press **Ctrl + K** to search for a tool.
4. Adjust the settings and click the action button, such as **Compress** or **Export**.
5. Choose where to save. When the job finishes, ByteCraft shows the new file's size. Click **Open output** to open it, or **Show in folder** to find it.

Your original file always stays as it was.

## What ByteCraft can do

| Studio | What you can do |
| --- | --- |
| **PDF Studio** | Merge, split, reorder, rotate, crop and resize pages. Compress, including to a target size. Convert to and from images, text, Office files, HTML and Markdown. Add text, images, signatures, watermarks, page numbers, headers and footers. Fill forms, redact, compare two PDFs, add searchable text with OCR (English and Bangla), protect with a password or unlock. |
| **Image Studio** | Convert between JPEG, PNG, WebP, BMP and TIFF. Compress, including to a target size. Resize, crop, rotate, flip and watermark. Remove hidden metadata such as GPS location. Convert SVG to images and create or split GIFs. |
| **Video Studio** | Convert between MP4, MKV, MOV, WebM and AVI. Compress with a side-by-side preview, or to a target size. Trim, merge, extract audio, make GIFs and save frames. |
| **Audio Studio** | Convert between MP3, WAV, FLAC, AAC, M4A, Ogg, Opus and AIFF. Compress, trim with fades, merge, normalize volume, change speed without changing pitch, and edit tags and cover art. |
| **DOC Studio** | Convert Word, Excel and PowerPoint files, and Markdown and HTML documents. |
| **Archive Studio** | Create, extract, convert and inspect ZIP, 7Z and TAR archives. Protect archives with a password. Preview and edit ZIP contents. |
| **Data Studio** | Convert CSV, TSV, JSON, YAML, TOML and XML. Calculate and verify file checksums. |
| **Jobs** | Run the same task on up to 32 files at once and save your favorite settings as presets. |

The [user guide](docs/user-guide.md) explains every tool step by step.

## Optional extras on Windows

Most tools work right after installing. A few use free programs you may already have:

- **Word, Excel and PowerPoint conversion:** install [LibreOffice](https://www.libreoffice.org/download/download-libreoffice/).
- **Searchable PDF (OCR):** install [Tesseract](https://github.com/tesseract-ocr/tesseract/releases). Select Bengali language data if you need Bangla.
- **Markdown, HTML and SVG conversion:** uses Microsoft Edge, which comes with Windows.

Restart ByteCraft after installing an extra.

## Troubleshooting

- **"Windows protected your PC" warning:** click **More info → Run anyway**. The beta installer isn't code-signed yet. See the [code signing page](docs/code-signing.md) for the plan.
- **A tool says an engine "is not set up yet" (Windows):** the engine download didn't finish. Connect to the Internet and run the installer again. It downloads only what's missing.
- **The Ubuntu command fails with "Unable to locate package" or dependency errors:** run `sudo apt update`, then run the install command again.
- **Uninstall on Windows:** **Settings → Apps → Installed apps → ByteCraft → Uninstall**. Tick **Delete the application data** to also remove the downloaded engines.
- **Uninstall on Ubuntu:** run `sudo apt remove byte-craft`.

More details are in the [installation guide](docs/install.md).

## License and privacy

ByteCraft is free and open source under the [MIT License](LICENSE). It doesn't collect or send your files or any usage information. See the [code signing policy and privacy statement](docs/code-signing.md).

## For developers

To build ByteCraft from source, run the tests, or point it at custom engine locations, see the [development notes](docs/development.md). The [master specification](ByteCraft_Codex_Master_Spec.md) and [project plan](docs/project-plan.md) describe the v0.1 scope and development status.
