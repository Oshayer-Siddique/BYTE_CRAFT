import type { Group, ToolId } from "./studio-tools";

const rasterIcon = "M3 4h18v16H3z M6 16l4-4 3 3 2-2 3 3 M7 8h1";

const paths = {
  audio: "M3 10v4 M7 7v10 M12 3v18 M17 7v10 M21 10v4",
  archive: "M3 4h18v5H3z M5 9v11h14V9 M10 13h4",
  studio: "M3 6h6l2 2h10v11H3z M3 6V4h7l2 2h7",
  grid: "M3.5 3.5h7v7h-7z M14 3.5h6.5v7H14z M3.5 14h7v6.5h-7z M14 14h6.5v6.5H14z",
  layers: "m3 8 9-5 9 5-9 5z M3 12l9 5 9-5 M3 16l9 5 9-5",
  edit: "M12 4H5v16h14v-7 M10 15l1-4 7-7 3 3-7 7z",
  target: "M4 9V4h5 M15 4h5v5 M20 15v5h-5 M9 20H4v-5 M12 8v8 M8 12h8",
  images: "M3 4h18v16H3z M7 16l4-4 3 3 2-2 3 3 M7 8h1",
  "pdf-jpg": rasterIcon,
  "pdf-png": rasterIcon,
  "pdf-webp": rasterIcon,
  "extract-images": rasterIcon,
  "pdf-text": "M5 3h10l4 4v14H5z M8 11h8 M8 15h8 M8 18h5",
  office: "M5 3h10l4 4v14H5z M14 3v5h5 M8 12h8 M8 16h8",
  ocr: "M3 8V4h4 M17 4h4v4 M21 16v4h-4 M7 20H3v-4 M7 10h10 M7 14h7",
  "fill-sign": "M5 3h14v18H5z M8 8h8 M8 12h5 M8 17l2-2 2 2 4-2",
  redact: "M5 3h14v18H5z M8 8h8 M8 12h8v3H8z M8 18h5",
  "remove-watermark": "M3 3l18 18 M4 13l4 6h10 M11 4l5 1 5 8-3 4",
  batch: "M7 3h13v14H7z M4 7H3v14h13v-1 M10 7h7 M10 11h7",
  compare: "M3 5h7v14H3z M14 5h7v14h-7z M5 9h3 M16 9h3 M5 13h3 M16 13h3",
  document: "M6 3h8l4 4v14H6z M14 3v5h4 M9 12h6 M9 16h6",
  optimize: "M3 7h18M3 12h18M3 17h18 M7 5v4 M16 10v4 M10 15v4",
  compress: "M4 4l6 6 M10 5v5H5 M20 20l-6-6 M14 19v-5h5 M16 3h5v5 M3 16v5h5",
  merge: "M5 3v5c0 4 7 3 7 8 M19 3v5c0 4-7 3-7 8 M12 14v7 m-4-4 4 4 4-4",
  split: "M12 21v-6c0-4-6-3-6-8V3 m-3 3 3-3 3 3 M12 15c0-4 6-3 6-8V3 m-3 3 3-3 3 3",
  reorder: "M3 6h11 M3 12h8 M3 18h11 M18 4v16 m-3-3 3 3 3-3",
  extract: "M11 4H4v16h13v-6 M11 12l9-9 M14 3h6v6",
  "add-image": "M3 5h13v14H3z M5 16l3-4 3 3 2-2 3 3 M7 8h1 M17 10h5 M19.5 7.5v5",
  unlock: "M6 10V7a6 6 0 0 1 12 0 M5 10h14v11H5z M12 14v3",
  protect: "M6 10V7a6 6 0 0 1 12 0v3 M5 10h14v11H5z M12 14v3",
  metadata: "M5 3h14v18H5z M12 10v6 M12 7h.01",
  "header-footer": "M5 3h14v18H5z M8 7h8 M8 17h8",
  "page-numbers": "M5 3h14v18H5z M9 11h6 M9 14h6 M11 9l-1 7 M14 9l-1 7",
  "image-watermark": rasterIcon,
  "text-watermark": "M4 4h16v16H4z M7 10l2 5 3-4 3 4 2-5",
  "add-text": "M4 7V4h13v3 M10.5 4v16 M7 20h7 M16 14h6 M19 11v6",
  crop: "M6 3v15h15 M3 6h15v15",
  resize: "M9 3H3v6 M15 3h6v6 M21 15v6h-6 M9 21H3v-6 M8 16l8-8 M11 8h5v5",
  rotate: "M7 6a8 8 0 1 1-2.5 9 M3 4v5h5 M9 10h6v7H9z",
  remove: "M5 7h14 M9 7V4h6v3 M7 7l1 13h8l1-13 M10 11v5 M14 11v5",
  insert: "M4 4h9l3 3v4 M4 4v16h9 M17 12v8 M13 16h8",
  duplicate: "M8 8h12v13H8z M5 16H3V3h12v2",
  blank: "M5 3h9l5 5v13H5z M14 3v6h5 M9 14h6 M12 11v6",
  reverse: "M4 7h15 m-4-4 4 4-4 4 M20 17H5 m4-4-4 4 4 4",
  file: "M5 3h9l5 5v13H5z M14 3v6h5",
  folder: "M3 8V5h6l2 2h9v3 M3 10h19l-3 9H3z",
  shield: "M12 2.8 20 6v6c0 5-5 8-8 9.5-3-1.5-8-4.5-8-9.5V6z m-3.5 9 2.5 2.5 4.5-5",
  arrow: "M4 12h15 m-6-6 6 6-6 6",
  back: "M20 12H5 m6-6-6 6 6 6",
  up: "m6 14 6-6 6 6",
  down: "m6 10 6 6 6-6",
  chevron: "m9 6 6 6-6 6",
  menu: "M3 6h18 M3 12h18 M3 18h18",
  close: "m6 6 12 12 M18 6 6 18",
  check: "m4 12 5 5L20 6",
  search: "M16 10a6 6 0 1 1-12 0 6 6 0 0 1 12 0z m-1.5 4.5 6 6",
  star: "m12 3 2.7 5.5 6.1.9-4.4 4.3 1 6.1-5.4-2.9-5.4 2.9 1-6.1-4.4-4.3 6.1-.9z",
} as const;

export type IconName = keyof typeof paths;
export const groupIcon: Record<Group, IconName> = { Organize: "layers", "Edit pages": "edit", Optimize: "compress", Convert: "images", Security: "shield" };

export function Icon({ name, size = 20 }: { name: ToolId | IconName; size?: number }) {
  return <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={paths[name]} /></svg>;
}

export function Brand() {
  return <div className="brand"><svg width="32" height="35" viewBox="0 0 32 35" aria-hidden="true"><path fill="#272e4b" d="M2 7 15 1l15 7-13 6z"/><path fill="#4b5ed0" d="m2 11 15 7 13-6v6l-13 6-15-7z"/><path fill="#272e4b" d="m2 21 15 7 13-6v6l-13 6-15-7z"/></svg>ByteCraft</div>;
}
