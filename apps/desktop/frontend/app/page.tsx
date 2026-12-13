"use client";

import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import ArchiveStudio from "./archive-studio";
import DataStudio from "./data-studio";
import VideoStudio from "./video-studio";
import AudioStudio from "./audio-studio";
import DocStudio from "./doc-studio";
import AppearanceControl from "./appearance";
import Workflow from "./workflow";
import ComparePdf from "./compare-pdf";
import PdfReader from "./pdf-reader";
import { usePdfPreview } from "./pdf-preview";
import ResultPanel, { formatBytes, type PdfResult, type SourceFile } from "./pdf-result";
import ToolSearch from "./tool-search";
import ImageStudio, { type ImageRequest, type ImageSummary } from "./image-studio";
import { acceptsImageTool, ImageTools, imageToolDetails, type ImageTool } from "./image-tools";
import ImagePlacement from "./pdf-image-placement";
import { TextPlacement } from "./pdf-placement";
import PdfEditor, { type PdfAction } from "./pdf-editor";
import { Brand, Icon, groupIcon } from "./studio-icon";
import { acceptsFiles, groups, selectionHint, tools, type Group, type ToolId, type StudioTool } from "./studio-tools";

type BatchProgress = { completed: number; total: number; file: string | null };

type Filter = Group | "Favorites" | null;
const previewTools = new Set<ToolId>([
  "crop", "add-text", "add-image", "fill-sign", "redact", "text-watermark", "image-watermark",
  "rotate", "resize", "reverse", "remove", "extract", "duplicate", "split", "ocr",
  "pdf-jpg", "pdf-png", "pdf-webp", "page-numbers", "header-footer",
]);
const FAVORITES_KEY = "bytecraft.favorite-tools.v1";

function FavoriteButton({ item, saved, toggle }: { item: StudioTool; saved: boolean; toggle: () => void }) {
  return <button className="favorite icon-button" type="button" aria-label={`Favorite ${item.name}`}
    aria-pressed={saved} title={saved ? "Remove from favorites" : "Add to favorites"} onClick={toggle}>
    <Icon name="star" size={16} />
  </button>;
}

function PaperStack() {
  return <div className="paper-art" aria-hidden="true"><i className="register top" /><i className="register bottom" />
    <div className="paper-stack"><div className="sheet sheet-back" /><div className="sheet sheet-mid" />
      <div className="sheet sheet-front"><div className="sheet-type">PDF</div><div className="engraving" /><div className="paper-rules" /></div>
    </div>
  </div>;
}

export default function Home() {
  const [studio, setStudio] = useState<"pdf" | "image" | "archive" | "data" | "video" | "audio" | "doc">("pdf");
  const [utilityBusy, setUtilityBusy] = useState(false);
  const [imageTool, setImageTool] = useState<ImageTool>("convert");
  const [imageResult, setImageResult] = useState<ImageSummary | null>(null);
  const [desktop, setDesktop] = useState(false);
  const [activity, setActivity] = useState<"idle" | "selecting" | "processing">("idle");
  const [batchProgress, setBatchProgress] = useState<BatchProgress | null>(null);
  const activeBatch = useRef(false);
  const [running, setRunning] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [files, setFiles] = useState<SourceFile[]>([]);
  const [selectionVersion, setSelectionVersion] = useState(0);
  const [order, setOrder] = useState<number[]>([]);
  const [result, setResult] = useState<PdfResult | null>(null);
  const [error, setError] = useState("");
  const [group, setGroup] = useState<Filter>(null);
  const [favorites, setFavorites] = useState<ToolId[]>([]);
  const [tool, setTool] = useState<StudioTool | null>(null);
  const [menu, setMenu] = useState(false);
  const [dragging, setDragging] = useState(false);
  const interaction = useRef(false);
  const [reader, setReader] = useState(false);
  const [thumbnails, setThumbnails] = useState(false);
  const sourceKind = files[0]?.kind;
  const reviewPages = Boolean(tool && sourceKind === "pdf" && files.length === 1 && previewTools.has(tool.id));
  const preview = usePdfPreview(reader || thumbnails || reviewPages, selectionVersion);
  const title = useRef<HTMLHeadingElement>(null);
  const busy = activity !== "idle";
  const compatible = tools.filter((item) => !files.length || acceptsFiles(item.id, files.length, sourceKind));
  const visible = compatible.filter((item) => !group || (group === "Favorites" ? favorites.includes(item.id) : item.group === group));

  useEffect(() => { void Promise.resolve().then(() => setDesktop(isTauri())); }, []);
  useEffect(() => {
    if (activity !== "processing") return;
    let active = true;
    const interval = window.setInterval(() => {
      void invoke<boolean>(studio === "image" ? "image_is_running" : "pdf_is_running").then(
        (value) => { if (active) setRunning(value); },
        () => { if (active) setRunning(false); },
      );
    }, 250);
    return () => { active = false; window.clearInterval(interval); };
  }, [activity, studio]);

  useEffect(() => {
    void Promise.resolve().then(() => {
      try {
        const stored: unknown = JSON.parse(localStorage.getItem(FAVORITES_KEY) ?? "[]");
        if (Array.isArray(stored)) setFavorites(tools.map((item) => item.id).filter((id) => stored.includes(id)));
      } catch { /* A fresh session can still use favorites when storage is unavailable. */ }
    });
  }, []);

  function toggleFavorite(id: ToolId) {
    const next = favorites.includes(id) ? favorites.filter((item) => item !== id) : [...favorites, id];
    setFavorites(next);
    try { localStorage.setItem(FAVORITES_KEY, JSON.stringify(next)); } catch { /* In-memory selection remains available. */ }
  }

  function navigate(next: StudioTool | null, filter: Filter = group) {
    setReader(false);
    setThumbnails(false);
    setTool(next);
    setGroup(filter);
    setMenu(false);
    setResult(null);
    setError("");
    requestAnimationFrame(() => {
      title.current?.focus({ preventScroll: true });
      window.scrollTo(0, 0);
    });
  }

  async function selectFiles(source: "pick_studio_image" | "select_saved_image" | "pick_images" | "pick_office" | "pick_document" | "pick_pdfs" | "take_pdf_drop" | "clear_pdf_selection" | "select_saved_pdf", requestedImageTool?: ImageTool) {
    if (interaction.current) return;
    interaction.current = true;
    setActivity("selecting");
    setError("");
    try {
      const selection = source === "clear_pdf_selection"
        ? await invoke<void>(source).then(() => [])
        : await invoke<SourceFile[] | null>(source, requestedImageTool ? {
            mode: requestedImageTool === "svg" || requestedImageTool === "gif" ? requestedImageTool : "still",
          } : undefined);
      if (selection) {
        setReader(false);
        setThumbnails(false);
        const preferred = requestedImageTool ?? imageTool;
        if (requestedImageTool && selection.length && acceptsImageTool(requestedImageTool, selection)) setImageTool(requestedImageTool);
        else if (selection[0]?.kind === "svg") setImageTool("svg");
        else if (selection[0]?.kind === "gif" || selection.length > 1) setImageTool("gif");
        else setImageTool(acceptsImageTool(preferred, selection) && selection.length ? preferred : "convert");
        setFiles(selection);
        setOrder(selection.map((_, index) => index));
        setSelectionVersion((version) => version + 1);
        setResult(null);
        setImageResult(null);
        if (selection[0]?.kind === "svg" || selection[0]?.kind === "gif") {
          setStudio("image");
          navigate(null, null);
        } else if (studio === "image" && selection.length && selection[0].kind !== "image") {
          setStudio("pdf");
          navigate(null, null);
        }
        if (source === "select_saved_pdf") navigate(null, null);
        else if (selection.length && tool && !acceptsFiles(tool.id, selection.length, selection[0].kind)
          && (tool.group === "Convert" || selection[0].kind !== "pdf")) navigate(null, null);
        else if (!tool) setGroup(null);
      }
    } catch (error) {
      setError(String(error));
    } finally { interaction.current = false; setActivity("idle"); }
  }

  const onFileDrag = useEffectEvent((phase: string) => {
    if (document.querySelector(".workflow-dialog[open]")) return;
    if (studio === "archive" || studio === "data" || studio === "video" || studio === "audio" || studio === "doc") return;
    setDragging(phase === "enter" && !interaction.current);
    if (phase === "drop" && !interaction.current) {
      document.querySelector<HTMLDialogElement>("dialog[open]")?.close();
      void selectFiles("take_pdf_drop");
    }
  });
  useEffect(() => {
    if (!desktop) return;
    let active = true;
    const subscription = listen<string>("studio-file-drag", ({ payload }) => {
      if (active) onFileDrag(payload);
    }, { target: "main" });
    void subscription.catch(() => { if (active) setError("File drop is unavailable. Use Choose PDFs to open files."); });
    return () => { active = false; void subscription.then((unlisten) => unlisten()).catch(() => {}); };
  }, [desktop]);

  useEffect(() => {
    if (!desktop) return;
    let listening = true;
    const subscription = listen<BatchProgress>("pdf-batch-progress", ({ payload }) => {
      if (listening && activeBatch.current) setBatchProgress(payload);
    }, { target: "main" });
    void subscription.catch(() => {});
    return () => {
      listening = false;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [desktop]);

  function move(position: number, offset: number) {
    setOrder((previous) => {
      const next = [...previous];
      const target = position + offset;
      if (target < 0 || target >= next.length) return previous;
      [next[position], next[target]] = [next[target], next[position]];
      return next;
    });
    setResult(null);
    setImageResult(null);
  }

  async function processPdf(action: PdfAction) {
    if (interaction.current) return;
    interaction.current = true;
    activeBatch.current = action.kind === "batch";
    setBatchProgress(null);
    setActivity("processing");
    setResult(null);
    setError("");
    try { setResult(await invoke<PdfResult | null>("run_pdf", { action })); }
    catch (error) { setError(String(error)); }
    finally { activeBatch.current = false; setBatchProgress(null); interaction.current = false; setRunning(false); setCancelling(false); setActivity("idle"); }
  }

  async function processImage(request: ImageRequest) {
    if (interaction.current) return;
    interaction.current = true;
    setActivity("processing");
    setImageResult(null);
    setError("");
    try { setImageResult(await invoke<ImageSummary | null>("run_studio_image", { request })); }
    catch (error) { setError(String(error)); }
    finally { interaction.current = false; setRunning(false); setCancelling(false); setActivity("idle"); }
  }

  function chooseImageTool(id: ImageTool) {
    setMenu(false);
    if (!files.length) { void selectFiles("pick_studio_image", id); return; }
    if (id === imageTool) return;
    setImageTool(id);
    setImageResult(null);
    setError("");
  }

  function switchStudio(next: "pdf" | "image" | "archive" | "data" | "video" | "audio" | "doc") {
    if (next === studio) { navigate(null, null); return; }
    setDragging(false);
    setStudio(next);
    setImageResult(null);
    navigate(null, null);
    if (next === "image" && files.length && sourceKind !== "image" && sourceKind !== "svg" && sourceKind !== "gif") void selectFiles("clear_pdf_selection");
  }

  async function cancel() {
    try { setCancelling(await invoke<boolean>(studio === "image" ? "cancel_studio_image" : "cancel_pdf")); }
    catch (error) { setError(String(error)); }
  }

  async function openOutput(containingFolder: boolean) {
    setError("");
    try { await invoke("open_pdf_output", { containingFolder }); }
    catch (cause) { setError(String(cause)); }
  }

  const status = activity === "selecting" ? "Choose source files."
    : activity === "processing" ? cancelling ? "Cancelling job…" : batchProgress ? batchProgress.file ? `Processing ${batchProgress.file} · ${batchProgress.completed} of ${batchProgress.total} files complete` : `Saving results · ${batchProgress.completed} of ${batchProgress.total} files complete` : running ? studio === "image" ? "Processing image…" : "Processing PDF…" : "Choose an output location."
    : imageResult ? imageResult.kind === "saved" ? "Saved the image copy." : imageResult.kind === "frames" ? `Saved ${imageResult.frames} frames.` : imageResult.kind === "target_original" ? "Retained the original image." : "Compression could not produce a smaller copy."
    : result?.kind === "no_savings" ? result.target_bytes !== null && result.input_bytes <= result.target_bytes ? "The original already meets the target size." : "Compression could not produce a smaller copy."
    : result?.kind === "protected" ? "Saved the protected PDF."
    : result?.kind === "text" ? "Saved the text file."
    : result?.kind === "files" ? `Saved ${result.files} ${result.files === 1 ? "file" : "files"}.`
    : result?.kind === "split" ? `Saved ${result.parts} PDF ${result.parts === 1 ? "file" : "files"}.`
    : result?.kind === "saved" ? `Saved ${result.pages} ${result.pages === 1 ? "page" : "pages"}.` : "";
  const picker = studio === "image" ? { command: "pick_studio_image", label: "Choose image", drop: "Drop your image here" } as const
    : (tool ? tool.id === "images" : sourceKind === "image")
    ? { command: "pick_images", label: "Choose images", drop: "Drop your images here" } as const
    : (tool ? tool.id === "document" : sourceKind === "document")
      ? { command: "pick_document", label: "Choose document", drop: "Drop your document here" } as const
      : (tool ? tool.id === "office" : sourceKind === "office")
        ? { command: "pick_office", label: "Choose Office document", drop: "Drop your Office document here" } as const
        : { command: "pick_pdfs", label: "Choose PDFs", drop: "Drop your PDFs here" } as const;
  const imageTask = imageToolDetails(imageTool);
  const pickingGif = studio === "image" && files.length > 0 && imageTool === "gif";
  const selectLabel = !files.length ? picker.label : pickingGif ? "Choose GIF or frames"
    : studio === "image" ? "Change image" : sourceKind === "document" || sourceKind === "office" ? "Change document" : "Change files";
  const select = <button className={files.length ? "secondary" : "intake-button"} disabled={!desktop || busy}
    onClick={() => selectFiles(picker.command, pickingGif ? "gif" : undefined)}>
    <Icon name="folder" size={17} />{selectLabel}
  </button>;
  const intake = !files.length ? <section className="intake" aria-label="Open files">
    <div className="intake-copy"><h2>{picker.drop}</h2><p>{studio === "image" ? "JPEG, PNG, WebP, BMP, TIFF, SVG, and GIF" : tool ? selectionHint(tool.id) : "Or browse for documents on your computer."}</p>
      {select}{!desktop && <small>File access requires the desktop app.</small>}
    </div>{studio === "pdf" ? <PaperStack /> : <span className="photo-credit">Namib Dune · NASA/JPL-Caltech/MSSS</span>}
  </section> : studio === "image" && files.length === 1 ? <section className="image-source" aria-label="Selected image">
    <span className="source-glyph"><Icon name="images" size={21} /></span>
    <div className="image-source-name"><strong title={files[0].name}>{files[0].name}</strong><small>{formatBytes(files[0].bytes)}</small></div>
    <div className="source-controls">{select}<button className="icon-button" aria-label="Clear selected image" title="Clear selected image" disabled={busy} onClick={() => selectFiles("clear_pdf_selection")}><Icon name="close" size={16} /></button></div>
  </section> : <section className="source-panel" aria-label={sourceKind === "image" || sourceKind === "svg" || sourceKind === "gif" ? "Selected images" : (sourceKind === "document" || sourceKind === "office") ? "Selected document" : "Selected PDFs"}>
    <div className="section-line"><h2>Source {files.length === 1 ? "file" : "files"} <span className="count">{files.length}</span></h2><div className="source-controls">{files.length === 1 && sourceKind === "pdf" && <button className="secondary" disabled={busy} onClick={() => setReader(true)}><Icon name="file" size={15} />Preview PDF</button>}<button className="clear-files" disabled={busy} onClick={() => selectFiles("clear_pdf_selection")}>Clear</button>{select}</div></div>
    <ol className="source-list">{order.map((file, position) => <li key={file}><Icon name="file" size={19} /><span className="filename" title={files[file].name}>{files[file].name}</span><span className="source-size">{formatBytes(files[file].bytes)}</span>
      {order.length > 1 && <div className="file-actions">
        <button className="icon-button" disabled={busy || position === 0} onClick={() => move(position, -1)} aria-label={`Move ${files[file].name} up`}><Icon name="up" size={16} /></button>
        <button className="icon-button" disabled={busy || position === order.length - 1} onClick={() => move(position, 1)} aria-label={`Move ${files[file].name} down`}><Icon name="down" size={16} /></button>
      </div>}</li>)}</ol>
  </section>;

  return <div className={studio === "image" ? "studio-shell image-shell" : "studio-shell"}>
    {dragging && <div className="drop-overlay"><div><Icon name="folder" size={32} /><strong>{studio === "image" ? "Drop to open your image" : "Drop to open PDFs, images, or documents"}</strong>{files.length > 0 && <span>Replace the current selection</span>}</div></div>}
    {reader && files.length === 1 && <PdfReader name={files[0].name} readerKey={files[0].reader_key} preview={preview} onClose={() => setReader(false)} />}
    <a className="skip-link" href="#content">Skip to workspace</a>
    <aside className={`rail ${menu ? "expanded" : ""}`}>
      <div className="brand-line"><Brand /><button className="menu-toggle icon-button" aria-expanded={menu} aria-controls="studio-nav" aria-label="Workspace navigation" onClick={() => setMenu(!menu)}><Icon name={menu ? "close" : "menu"} /></button></div>
      <nav id="studio-nav" aria-label="Workspace">
        <p className="rail-label">Workspace</p>
        <button aria-current={studio === "pdf" && !group ? "page" : undefined} disabled={busy || utilityBusy} onClick={() => switchStudio("pdf")}><Icon name="studio" />PDF Studio</button>
        <button aria-current={studio === "image" ? "page" : undefined} disabled={busy || utilityBusy} onClick={() => switchStudio("image")}><Icon name="images" />Image Studio</button>
        <button aria-current={studio === "video" ? "page" : undefined} disabled={busy || utilityBusy} onClick={() => switchStudio("video")}><Icon name="images" />Video Studio</button>
        <button aria-current={studio === "audio" ? "page" : undefined} disabled={busy || utilityBusy} onClick={() => switchStudio("audio")}><Icon name="audio" />Audio Studio</button>
        <button aria-current={studio === "doc" ? "page" : undefined} disabled={busy || utilityBusy} onClick={() => switchStudio("doc")}><Icon name="document" />DOC Studio</button>
        <button aria-current={studio === "archive" ? "page" : undefined} disabled={busy || utilityBusy} onClick={() => switchStudio("archive")}><Icon name="archive" />Archive Studio</button>
        <button aria-current={studio === "data" ? "page" : undefined} disabled={busy || utilityBusy} onClick={() => switchStudio("data")}><Icon name="grid" />Data Studio</button>
        {studio === "pdf" && <>
        <button aria-current={group === "Favorites" ? "page" : undefined} disabled={busy} onClick={() => navigate(null, "Favorites")}><Icon name="star" />Favorites</button>
        <p className="rail-label collection-label">Tool groups</p>
        {groups.map((item) => <button key={item} aria-current={group === item ? "page" : undefined} disabled={busy} onClick={() => navigate(null, item)}><Icon name={groupIcon[item]} />{item}</button>)}
        </>}
      </nav>
      <AppearanceControl />
    </aside>
    <main id="content" className="workspace">
      <header className="topline"><div className="crumb"><Icon name="grid" size={15} /><span>Workspace</span><Icon name="chevron" size={12} /><b>{studio === "doc" ? "DOC Studio" : studio === "audio" ? "Audio Studio" : studio === "video" ? "Video Studio" : studio === "data" ? "Data Studio" : studio === "archive" ? "Archive Studio" : studio === "image" ? "Image Studio" : "PDF Studio"}</b></div><div className="top-actions"><Workflow disabled={!desktop || busy || utilityBusy || reader} />{studio === "pdf" && <ToolSearch items={compatible} disabled={busy || reader} onChoose={(item) => navigate(item, null)} />}<span className="local-indicator"><i />On device</span></div></header>
      <div className={studio === "image" && files.length ? "desk image-editing" : "desk"}>
        {studio === "doc" ? <>
          <header className="page-heading"><h1 tabIndex={-1} ref={title}>DOC Studio</h1>
            <p>Convert documents, spreadsheets, and slides on your device.</p></header>
          <DocStudio desktop={desktop} onBusy={setUtilityBusy} />
        </> : studio === "audio" ? <>
          <header className="page-heading"><h1 tabIndex={-1} ref={title}>Audio Studio</h1>
            <p>Convert, edit, and listen to audio on your device.</p></header>
          <AudioStudio desktop={desktop} onBusy={setUtilityBusy} />
        </> : studio === "video" ? <>
          <header className="page-heading"><h1 tabIndex={-1} ref={title}>Video Studio</h1>
            <p>Compress video files on your device.</p></header>
          <VideoStudio desktop={desktop} onBusy={setUtilityBusy} />
        </> : studio === "data" ? <>
          <header className="page-heading"><h1 tabIndex={-1} ref={title}>Data Studio</h1>
            <p>Work with data files and verify checksums on your device.</p></header>
          <DataStudio desktop={desktop} onBusy={setUtilityBusy} />
        </> : studio === "archive" ? <>
          <header className="page-heading"><h1 tabIndex={-1} ref={title}>Archive Studio</h1>
            <p>Create, open, and manage archives on your device.</p></header>
          <ArchiveStudio desktop={desktop} onBusy={setUtilityBusy} />
        </> : <>
        {tool && <button className="back" disabled={busy} onClick={() => navigate(null)}><Icon name="back" size={16} />Back to tools</button>}
        <header className="page-heading"><div className="title-line"><h1 tabIndex={-1} ref={title}>{studio === "image" ? files.length ? imageTask.label : "Image Studio" : tool?.name ?? group ?? "PDF Studio"}</h1>{tool && <FavoriteButton item={tool} saved={favorites.includes(tool.id)} toggle={() => toggleFavorite(tool.id)} />}</div><p>{studio === "image" ? files.length ? imageTask.hint : "Open an image or start with the tool you need." : tool?.description ?? (group === "Favorites" ? "Your saved tools, ready to use." : group ? "Select a tool to work on your documents." : "Organize, edit and compress your documents locally.")}</p></header>
        {(tool || !group || files.length > 0) && intake}
        <div className="feedback" role="status" aria-live="polite">{status && <div className={result || imageResult ? "completion-status" : "progress-box"}>{status}</div>}</div>
        {studio === "image" && files.length > 0 && <ImageTools active={imageTool} files={files} busy={busy} choose={chooseImageTool} />}
        {batchProgress && <progress className="batch-progress" aria-label="Batch files complete" value={batchProgress.completed} max={batchProgress.total} />}
        {result && <ResultPanel result={result} selectedBytes={files.reduce((total, file) => total + file.bytes, 0)} busy={busy} onUse={() => selectFiles("select_saved_pdf")} onOpen={openOutput} />}
        {running && <button className="secondary" disabled={cancelling} onClick={cancel}>Cancel job</button>}
        {error && <p className="error-box" role="alert">{error}</p>}
        {studio === "image" && !files.length ? <section className="image-start-tools" aria-label="Start with a tool">
          <h2>Start with a tool</h2>
          <ImageTools library files={files} active={imageTool} busy={!desktop || busy} choose={chooseImageTool} />
        </section>
          : studio === "image" ? <ImageStudio tool={imageTool} key={selectionVersion} files={files} order={order} busy={busy} run={processImage}
          result={imageResult} onUse={() => selectFiles("select_saved_image")} onOpen={openOutput} />
          : tool ? files.length > 0 && (acceptsFiles(tool.id, files.length, sourceKind)
          ? tool.id === "compare" ? <ComparePdf key={`${selectionVersion}-${order.join("-")}`} revision={selectionVersion} order={order} names={files.map((file) => file.name)} />
          : tool.id === "add-text" ? <TextPlacement key={selectionVersion} preview={preview} busy={busy} run={processPdf} />
            : tool.id === "add-image" ? <ImagePlacement key={selectionVersion} preview={preview} busy={busy} run={processPdf} />
            : <PdfEditor key={`${tool.id}-${selectionVersion}`} id={tool.id} order={order} busy={busy} run={processPdf} preview={preview} showThumbnails={thumbnails} setShowThumbnails={setThumbnails} />
          : <p className="setting-note">{selectionHint(tool.id)}</p>)
          : <section className="library" aria-label="Tool library">
            <div className="section-line"><h2>{files.length ? "Compatible tools" : "Tool library"} <span className="count">{visible.length}</span></h2></div>
            <div className="tool-grid">{visible.map((item) => <div className="tool-tile" key={item.id}><button className="tool-card" disabled={busy} onClick={() => navigate(item)}>
              <span className={`tool-icon tone-${item.group.split(" ")[0].toLowerCase()}`}><Icon name={item.id} size={21} /></span>
              <strong>{item.name}</strong><span className="description">{item.description}</span>
            </button><FavoriteButton item={item} saved={favorites.includes(item.id)} toggle={() => toggleFavorite(item.id)} /></div>)}</div>
            {!visible.length && <p className="setting-note">{group === "Favorites" && !favorites.length ? "Select the star on a tool to save it here." : "No tools in this group accept the selected files."} <button className="text-button" onClick={() => navigate(null, null)}>Browse tools</button></p>}
          </section>}
        </>}
      </div>
    </main>
  </div>;
}
