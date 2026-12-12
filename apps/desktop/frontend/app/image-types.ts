export const formats = [
  { id: "png", name: "PNG" }, { id: "jpeg", name: "JPEG" },
  { id: "webp", name: "WebP" }, { id: "bmp", name: "BMP" }, { id: "tiff", name: "TIFF" }, { id: "gif", name: "GIF still frame" },
] as const;
export const compressionFormats = [
  { id: "png", name: "PNG optimization" }, { id: "jpeg", name: "JPEG" },
  { id: "webp_lossless", name: "WebP lossless" }, { id: "webp_lossy", name: "WebP lossy" },
] as const;
export type Format = typeof formats[number]["id"];
export type CompressionFormat = typeof compressionFormats[number]["id"];
export type ResizeMode = "fit" | "fill" | "exact";
export type Size = { kind: "percent"; percent: number } | { kind: "pixels"; width: number; height: number; mode: ResizeMode };
export type ImageRequest = { kind: "convert"; format: Format; quality: number }
  | { kind: "compress"; format: CompressionFormat; quality: number }
  | { kind: "target"; format: "jpeg" | "webp"; bytes: number; minimum_quality: number; allow_resize: boolean }
  | { kind: "gif_create"; order: number[]; delay_ms: number; plays: number }
  | { kind: "gif_extract" }
  | { kind: "svg"; format: "png" | "jpeg" | "webp"; size: [number, number] | null; quality: number }
  | { kind: "clean_metadata" }
  | { kind: "watermark"; format: Format; content: { kind: "text"; text: string; color: [number, number, number] } | { kind: "logo"; base64: string };
      x_percent: number; y_percent: number; width_percent: number; opacity: number }
  | { kind: "rotate"; format: Format; degrees: number; horizontal: boolean; vertical: boolean }
  | { kind: "crop"; format: Format; x: number; y: number; width: number; height: number }
  | { kind: "resize"; format: Format; quality: number; size: Size };
export type ImageSummary = { kind: "saved"; path: string; format: string; width: number; height: number; input_bytes: number; output_bytes: number; target_bytes: number | null; quality: number | null }
  | { kind: "frames"; path: string; frames: number; output_bytes: number }
  | { kind: "target_original"; input_bytes: number; target_bytes: number; smallest_candidate: number | null }
  | { kind: "no_savings"; input_bytes: number; candidate_bytes: number };
export type Preview = { format: string; width: number; height: number; png: string };

