# ByteCraft development environment

Observed on December 10, 2026 from the project directory.

| Area | Observation |
| --- | --- |
| OS | Ubuntu 24.04.5 LTS in WSL2, kernel 6.18.58.1-microsoft-standard-WSL2, x86-64 |
| CPU | Intel Core i5-10300H. WSL exposes 6 logical CPUs and reports 3 cores with 2 threads per core |
| Memory | 9.7 GiB RAM and 4.0 GiB swap visible in WSL |
| Storage | Project and /tmp share the WSL filesystem. 1007 GiB total and 937 GiB available at inspection |
| Graphics | NVIDIA GTX 1650 visible through nvidia-smi. WSLg display variables are set. Application rendering and FFmpeg hardware encoders still need verification |
| Build tools | Git 2.43.0, GCC and Make available. Rust, Cargo, rustup, and pkg-config absent from PATH |
| Frontend | Node 24.22.3, npm 11.19.1, pnpm 9.0.0, Corepack 0.36.0. User NVM directory present |
| GitHub | GitHub CLI installed. No active gh login and no project remote configured |
| Native engines | ffmpeg, ffprobe, qpdf, libreoffice, pandoc, 7z and 7zz absent from PATH |
| Native libraries | Ubuntu runtime packages libwebp7 1.3.2 and libheif1 1.17.6 present. Development headers and remaining native capabilities are unverified or absent |

Use WSL for daily development and native platform environments for release verification. Test the installed Windows desktop app with WebView2 and the Linux packages on clean native Linux environments. The host GPU remains optional.

## Foundation setup

BYCR-2 installed Rust 1.100.1 with Cargo, rustfmt, and Clippy through user-level rustup. Node and npm were reused. Local native Tauri compilation requires the Ubuntu development packages listed in the verification workflow. This WSL session requires password-based sudo for package installation.
