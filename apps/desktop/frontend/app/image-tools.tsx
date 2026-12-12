import type { SourceFile } from "./pdf-result";
import { Icon, type IconName } from "./studio-icon";

const groups = [
  { name: "Edit", tools: [
    { id: "crop", label: "Crop", icon: "crop", hint: "Frame a subject or trim an edge" },
    { id: "resize", label: "Resize", icon: "resize", hint: "Set dimensions or scale by percentage" },
    { id: "rotate", label: "Rotate & flip", icon: "rotate", hint: "Turn or mirror the image" },
    { id: "watermark", label: "Watermark", icon: "text-watermark", hint: "Place a signature, text, or logo" },
  ] },
  { name: "Optimize", tools: [
    { id: "compress", label: "Compress", icon: "compress", hint: "Save a smaller image copy" },
    { id: "target", label: "Target size", icon: "target", hint: "Fit a file-size limit" },
    { id: "metadata", label: "Metadata", icon: "metadata", hint: "Inspect tags and remove location data" },
  ] },
  { name: "Export", tools: [
    { id: "convert", label: "Convert", icon: "reverse", hint: "Change the image format" },
    { id: "svg", label: "SVG Converter", icon: "layers", hint: "Render vector artwork as an image" },
    { id: "gif", label: "GIF Tools", icon: "images", hint: "Create an animation or extract frames" },
  ] },
] as const satisfies ReadonlyArray<{ name: string; tools: ReadonlyArray<{ id: string; label: string; icon: IconName; hint: string }> }>;

export type ImageTool = typeof groups[number]["tools"][number]["id"];

export function acceptsImageTool(tool: ImageTool, files: SourceFile[]) {
  if (!files.length) return true;
  if (files.length > 1) return tool === "gif" && files[0].kind === "image";
  if (files[0].kind === "svg") return tool === "svg";
  if (tool === "gif") return files[0].kind === "gif" || files[0].kind === "image";
  return tool !== "svg" && (files[0].kind === "image" || files[0].kind === "gif");
}

export function ImageTools({ library = false, files, active, busy, choose }: {
  library?: boolean; files: SourceFile[]; active: ImageTool; busy: boolean; choose: (id: ImageTool) => void;
}) {
  return <div className={library ? "image-library" : "image-tool-nav"} aria-label="Image tools">
    {groups.map(group => {
      const items = group.tools.filter(item => acceptsImageTool(item.id, files));
      if (!items.length) return null;
      return <section key={group.name}><h3>{group.name}</h3>
        {items.map(item => <button key={item.id} type="button" disabled={busy}
          aria-pressed={library ? undefined : item.id === active} onClick={() => choose(item.id)}>
          <span className="image-tool-icon"><Icon name={item.icon} size={18} /></span>
          <span><strong>{item.label}</strong>{library && <small>{item.hint}</small>}</span>
          {library && <Icon name="chevron" size={14} />}
        </button>)}
      </section>;
    })}
  </div>;
}

export function ImageToolSelect({ active, files, busy, choose }: {
  active: ImageTool; files: SourceFile[]; busy: boolean; choose: (tool: ImageTool) => void;
}) {
  return <label className="mobile-image-tool">Tool
    <select value={active} disabled={busy} onChange={event => choose(event.target.value as ImageTool)}>
      {groups.map(group => <optgroup key={group.name} label={group.name}>
        {group.tools.filter(item => acceptsImageTool(item.id, files)).map(item =>
          <option key={item.id} value={item.id}>{item.label}</option>)}
      </optgroup>)}
    </select>
  </label>;
}
