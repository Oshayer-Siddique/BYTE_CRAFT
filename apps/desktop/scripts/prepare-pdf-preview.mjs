import { cp, mkdir, rm } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const source = dirname(require.resolve("pdfjs-dist/package.json"));
const target = fileURLToPath(new URL("../frontend/public/pdf-preview/", import.meta.url));

await rm(target, { recursive: true, force: true });
await mkdir(join(target, "wasm"), { recursive: true });
await Promise.all([
  cp(join(source, "legacy/build/pdf.worker.min.mjs"), join(target, "pdf.worker.mjs")),
  ...["cmaps", "standard_fonts", "LICENSE"].map((name) =>
    cp(join(source, name), join(target, name), { recursive: true }),
  ),
  ...[
    "jbig2_nowasm_fallback.js", "openjpeg_nowasm_fallback.js",
    "LICENSE_JBIG2", "LICENSE_OPENJPEG", "LICENSE_PDFJS_JBIG2", "LICENSE_PDFJS_OPENJPEG",
  ].map((name) => cp(join(source, "wasm", name), join(target, "wasm", name))),
]);

const mermaidSource = dirname(require.resolve("mermaid/package.json"));
const mermaidTarget = fileURLToPath(new URL("../frontend/public/document-renderer/", import.meta.url));
await mkdir(mermaidTarget, { recursive: true });
await Promise.all([
  cp(join(mermaidSource, "dist", "mermaid.min.js"), join(mermaidTarget, "mermaid.min.js")),
  cp(join(mermaidSource, "LICENSE"), join(mermaidTarget, "LICENSE")),
]);
