import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { promisify } from "node:util";

const execute = promisify(execFile);
const arguments_ = process.argv.slice(2);
assert.equal(process.platform, "win32", "Run this smoke test in a Windows desktop session.");
assert.equal(arguments_.length, 2, "usage: node scripts/smoke_windows_pdf.mjs <ByteCraft.exe> <qpdf.exe>");
const [exe, qpdf] = arguments_.map((path) => resolve(path));
const directory = await mkdtemp(join(tmpdir(), "bytecraft-desktop-smoke-"));
const input = join(directory, "input.pdf");
const second = join(directory, "second.pdf");
const compressed = join(directory, "compressed.pdf");
const extracted = join(directory, "extracted.pdf");
const merged = join(directory, "merged.pdf");

function fixture(pageMarker) {
  const content = `BT /F1 8 Tf 10 10 Td (${pageMarker} ${"ByteCraft desktop PDF smoke test ".repeat(300)}) Tj ET\n`;
  const objects = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
    `<< /Length ${content.length} >>\nstream\n${content}endstream`,
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
  ];
  let pdf = "%PDF-1.4\n";
  const offsets = objects.map((object, index) => {
    const offset = pdf.length;
    pdf += `${index + 1} 0 obj\n${object}\nendobj\n`;
    return offset;
  });
  const xref = pdf.length;
  pdf += "xref\n0 6\n0000000000 65535 f \n";
  for (const offset of offsets) pdf += `${String(offset).padStart(10, "0")} 00000 n \n`;
  return Buffer.from(pdf + `trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`);
}

async function poll(check, message, milliseconds = 15_000) {
  const deadline = Date.now() + milliseconds;
  while (Date.now() < deadline) {
    const value = await check();
    if (value) return value;
    await delay(150);
  }
  throw new Error(message);
}

async function availablePort() {
  const server = createServer().listen(0, "127.0.0.1");
  await new Promise((resolve, reject) => {
    server.once("listening", resolve);
    server.once("error", reject);
  });
  const { port } = server.address();
  await new Promise((resolve) => server.close(resolve));
  return port;
}

async function nativeDialog(pid, filename = "") {
  const script = String.raw`
    $ErrorActionPreference = 'Stop'
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    $ProgressPreference = 'SilentlyContinue'
    Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class ByteCraftDialog {
      [DllImport("user32.dll", EntryPoint="SendMessageTimeoutW", CharSet=CharSet.Unicode)]
      public static extern IntPtr Text(IntPtr window, uint message, IntPtr wParam, string text, uint flags, uint milliseconds, out IntPtr result);
      [DllImport("user32.dll", EntryPoint="PostMessageW")]
      public static extern bool Post(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
}
'@
    $root = [System.Windows.Automation.AutomationElement]::RootElement
    $condition = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ProcessIdProperty, [int]$env:BYTECRAFT_SMOKE_PID)
    $scope = [System.Windows.Automation.TreeScope]::Subtree
    $class = [System.Windows.Automation.AutomationElement]::ClassNameProperty
    $dialogCondition = [System.Windows.Automation.AndCondition]::new($condition, [System.Windows.Automation.PropertyCondition]::new($class, '#32770'))
    $id = [System.Windows.Automation.AutomationElement]::AutomationIdProperty
    $editType = [System.Windows.Automation.PropertyCondition]::new($class, 'Edit')
    $deadline = (Get-Date).AddSeconds(12)
    do {
      $dialog = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $dialogCondition)
      if ($dialog) {
        $field = $dialog.FindFirst($scope, $editType)
        $button = $dialog.FindFirst($scope, [System.Windows.Automation.PropertyCondition]::new($id, '1'))
        if ($button -and ($field -or -not $env:BYTECRAFT_SMOKE_FILE)) {
          if ($env:BYTECRAFT_SMOKE_FILE) {
            $result = [IntPtr]::Zero
            $sent = [ByteCraftDialog]::Text([IntPtr]$field.Current.NativeWindowHandle, 0x000C, [IntPtr]::Zero, $env:BYTECRAFT_SMOKE_FILE, 2, 3000, [ref]$result)
            if ($sent -eq [IntPtr]::Zero -or $result -eq [IntPtr]::Zero) { throw 'Could not set file name.' }
          }
          if (-not [ByteCraftDialog]::Post([IntPtr]$dialog.Current.NativeWindowHandle, 0x0111, [IntPtr]1, [IntPtr]$button.Current.NativeWindowHandle)) { throw 'Could not submit file dialog.' }
          exit 0
        }
      }
      Start-Sleep -Milliseconds 150
    } while ((Get-Date) -lt $deadline)
    if (-not $dialog) { throw 'Could not locate the native dialog.' }
    if ($env:BYTECRAFT_SMOKE_FILE -and -not $field) { throw 'Could not locate the file name edit field.' }
    throw 'Could not locate the dialog submit button.'
  `;
  try {
    await execute("powershell.exe", ["-NoProfile", "-NonInteractive", "-EncodedCommand", Buffer.from(script, "utf16le").toString("base64")], {
      timeout: 20_000,
      env: { ...process.env, BYTECRAFT_SMOKE_PID: String(pid), BYTECRAFT_SMOKE_FILE: filename },
    });
  } catch (error) {
    throw new Error(error.stderr?.match(/<S S="Error">(.*?)<\/S>/)?.[1] ?? "Windows file dialog automation failed.");
  }
}

const original = fixture("Input marker.");
const secondOriginal = fixture("Second marker.");
await Promise.all([writeFile(input, original), writeFile(second, secondOriginal)]);

const port = await availablePort();
const app = spawn(exe, [], {
  env: {
    ...process.env,
    BYTECRAFT_QPDF: qpdf,
    WEBVIEW2_USER_DATA_FOLDER: join(directory, "webview-profile"),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
  },
  stdio: "inherit",
});
const closed = new Promise((resolveExit) => {
  app.once("exit", resolveExit);
  app.once("error", resolveExit);
});
let socket;
try {
  const target = await poll(async () => {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(1000) });
      return (await response.json()).find(({ type }) => type === "page");
    } catch { return null; }
  }, "ByteCraft WebView2 did not start.");
  socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.addEventListener("open", resolve, { once: true });
    socket.addEventListener("error", reject, { once: true });
  });
  let nextId = 0;
  function command(method, params) {
    return new Promise((resolve, reject) => {
      const id = ++nextId;
      const timeout = setTimeout(() => reject(new Error("WebView2 debugger timed out.")), 4_000);
      const handle = (event) => {
        const response = JSON.parse(event.data);
        if (response.id !== id) return;
        clearTimeout(timeout);
        socket.removeEventListener("message", handle);
        if (response.error || response.result?.exceptionDetails) {
          reject(new Error(JSON.stringify(response)));
        } else resolve(response.result);
      };
      socket.addEventListener("message", handle);
      socket.send(JSON.stringify({ id, method, params }));
    });
  }
  async function evaluate(expression) {
    return (await command("Runtime.evaluate", { expression, returnByValue: true })).result.value;
  }
  async function click(label, accessible = false) {
    const field = accessible ? 'button.getAttribute("aria-label")' : "button.textContent";
    const button = `[...document.querySelectorAll("button")].find(button => ${field} === ${JSON.stringify(label)} && !button.disabled)`;
    await poll(() => evaluate(`Boolean(${button})`), `"${label}" never became ready.`);
    await evaluate(`${button}.click()`);
  }
  async function waitForResult(label) {
    const errorExpression = 'document.querySelector("[role=alert]")?.textContent';
    await poll(
      () => evaluate(`${errorExpression} || [...document.querySelectorAll("[role=status]")].some(status => status.textContent?.startsWith("Saved "))`),
      `"${label}" did not finish.`,
    );
    const error = await evaluate(errorExpression);
    assert(!error, error);
  }
  async function save(label, path, pages) {
    await click(label);
    await nativeDialog(app.pid, path);
    await waitForResult(label);
    await execute(qpdf, ["--check", path]);
    const count = await execute(qpdf, ["--show-npages", path]);
    assert.equal(Number(count.stdout.trim()), pages);
  }

  async function openTool(name) {
    const selector = `[...document.querySelectorAll(".tool-card")].find(card => card.querySelector("strong")?.textContent === ${JSON.stringify(name)})`;
    await poll(() => evaluate(`Boolean(${selector} && !${selector}.disabled)`), `Tool "${name}" was unavailable.`);
    await evaluate(`${selector}.click()`);
  }
  async function switchTool(name) {
    await click("Back to tools");
    await openTool(name);
  }
  async function changeFiles(names) {
    await click("Back to tools");
    await click("Change files");
    await nativeDialog(app.pid, names);
  }

  async function key(key, code, virtualCode, modifiers = 0) {
    const params = { key, code, windowsVirtualKeyCode: virtualCode, modifiers };
    await command("Input.dispatchKeyEvent", { type: "rawKeyDown", ...params });
    await command("Input.dispatchKeyEvent", { type: "keyUp", ...params });
  }
  await poll(() => evaluate('window.isTauri && document.querySelector(".search-launch") && !document.querySelector(".intake-button").disabled'), "Studio did not start.");
  for (const appearance of ["dark", "light"]) {
    await evaluate(`(() => {
      const select = document.querySelector(".appearance-control select");
      select.value = ${JSON.stringify(appearance)};
      select.dispatchEvent(new Event("change", { bubbles: true }));
    })()`);
    await poll(() => evaluate(`document.documentElement.dataset.theme === ${JSON.stringify(appearance)}`), "Appearance did not change.");
  }
  await click("Favorite Compress PDF", true);
  await click("Favorites");
  await poll(() => evaluate('document.querySelectorAll(".tool-card").length === 1 && document.querySelector(".tool-card strong").textContent === "Compress PDF"'), "Favorite tool did not reach its collection.");
  await key("k", "KeyK", 75, 2);
  await poll(() => evaluate('document.querySelector("dialog[open] input") === document.activeElement'), "Tool search did not receive focus.");
  await command("Input.insertText", { text: "compress" });
  await key("Enter", "Enter", 13);
  await poll(() => evaluate('document.querySelector("h1").textContent === "Compress PDF"'), "Keyboard search did not open Compress PDF.");
  await click("Choose PDFs");
  await nativeDialog(app.pid, input);
  async function selectOption(selector, value) {
    await poll(() => evaluate(`Boolean(document.querySelector(${JSON.stringify(selector)}))`), "The settings field did not render.");
    await evaluate(`(() => {
      const select = document.querySelector(${JSON.stringify(selector)});
      select.value = ${JSON.stringify(value)};
      select.dispatchEvent(new Event("change", { bubbles: true }));
    })()`);
  }
  await selectOption(".editor-fields select", "strong");
  await save("Compress PDF", join(directory, "compression-strong.pdf"), 1);
  assert.equal(await evaluate('document.querySelector(".result-panel .crop-help").textContent'), "Lossless compression");
  await selectOption(".editor-fields select", "lossless");
  await switchTool("Target-Size PDF Compression");
  await selectOption(".editor-fields select", "KB");
  await evaluate('document.querySelector(".editor-fields input").focus(); document.querySelector(".editor-fields input").select()');
  await command("Input.insertText", { text: "1" });
  await save("Compress to target", join(directory, "target-size.pdf"), 1);
  assert(await evaluate('document.querySelector(".result-panel").textContent.includes("Target met.")'));
  await switchTool("Compress PDF");
  await save("Compress losslessly", compressed, 1);
  const output = await readFile(compressed);
  assert(output.length < original.length);
  const sizes = await evaluate('Array.from(document.querySelectorAll(".result-measures dd"), d => d.title.replace(/[^0-9]/g, ""))');
  assert.deepEqual(sizes.map(Number), [original.length, output.length, original.length - output.length]);
  await click("Use saved PDF");
  await poll(() => evaluate('document.querySelector(".source-list .filename")?.textContent === "compressed.pdf"'), "The saved file did not become the new source.");
  await openTool("Compress PDF");
  await click("Compress losslessly");
  const redundant = join(directory, "redundant.pdf");
  await nativeDialog(app.pid, redundant);
  await poll(() => evaluate('document.querySelector(".result-heading h2")?.textContent === "Original retained"'), "Compression did not report a no-savings result.");
  await assert.rejects(readFile(redundant), { code: "ENOENT" });

  await switchTool("Optimize PDF");
  await evaluate('document.querySelectorAll(".option-list input").forEach(box => box.click())');
  const optimized = join(directory, "optimized.pdf");
  await save("Save optimized PDF", optimized, 1);
  const linearization = await execute(qpdf, ["--check-linearization", optimized]);
  assert.match(linearization.stdout, /no linearization errors/);

  await switchTool("Extract pages");
  await evaluate('document.querySelector(".editor-fields input").focus()');
  await command("Input.insertText", { text: "1" });
  await save("Extract pages", extracted, 1);

  await changeFiles(`"${input}" "${second}"`);
  const first = await poll(
    () => evaluate('document.querySelectorAll("ol li").length === 2 && document.querySelector("ol li span").textContent'),
    "Two selected PDFs never reached the workspace.",
  );
  if (first === "input.pdf") await click("Move input.pdf down", true);
  await openTool("Compare PDFs");
  await poll(() => evaluate('document.querySelector(".compare-changes")?.textContent.includes("1 changed page") && document.querySelectorAll(".compare-pages canvas:not([hidden])").length === 2'), "The PDF comparison did not find the changed page.");
  await switchTool("Batch Processing");
  await evaluate(`(() => {
    window.batchUpdates = [];
    const observer = new MutationObserver(() => {
      const status = document.querySelector(".progress-box")?.textContent;
      if (status?.includes("files complete")) window.batchUpdates.push(status);
    });
    observer.observe(document.querySelector(".feedback"), { childList: true, subtree: true, characterData: true });
  })()`);
  await click("Run batch");
  await nativeDialog(app.pid);
  await waitForResult("Batch Processing");
  assert(await evaluate('window.batchUpdates.some(status => status.includes(".pdf") && status.includes("files complete"))'), "The current batch file was not reported.");
  assert(await evaluate('[...document.querySelectorAll(".result-actions button")].some(button => button.textContent === "Open output")'), "The batch result was missing its Open output action.");
  const batch = join(directory, "second-batch");
  assert.deepEqual((await readdir(batch)).sort(), ["01-second-output", "02-input-output"]);
  await switchTool("Merge PDFs");
  await save("Merge PDFs", merged, 2);
  const inspected = join(directory, "merge-check.qdf");
  await execute(qpdf, ["--qdf", "--stream-data=uncompress", merged, inspected]);
  const mergedContent = await readFile(inspected, "latin1");
  const firstMarker = mergedContent.indexOf("Input marker.");
  const secondMarker = mergedContent.indexOf("Second marker.");
  assert(secondMarker >= 0 && firstMarker > secondMarker, "The GUI-selected merge order was not preserved.");

  await changeFiles(merged);
  await click("Preview PDF");
  const pageCanvas = '.reader-area canvas:not([hidden])';
  await poll(() => evaluate(`document.querySelector(${JSON.stringify(pageCanvas)})?.getAttribute("aria-label") === "Preview of page 1"`), "The first full page did not render.");
  await click("Next page", true);
  await poll(() => evaluate(`document.querySelector(${JSON.stringify(pageCanvas)})?.getAttribute("aria-label") === "Preview of page 2"`), "Page navigation failed.");
  const widthBeforeZoom = await evaluate(`document.querySelector(${JSON.stringify(pageCanvas)}).getBoundingClientRect().width`);
  await evaluate(`(() => {
    const zoom = document.querySelector(".reader-zoom select");
    zoom.value = "2";
    zoom.dispatchEvent(new Event("change", { bubbles: true }));
  })()`);
  await poll(() => evaluate(`document.querySelector(${JSON.stringify(pageCanvas)})?.getBoundingClientRect().width > ${widthBeforeZoom * 1.8}`), "Preview zoom did not enlarge the page.");
  await selectOption('[aria-label="Page view"]', "scroll");
  await poll(() => evaluate('document.querySelector(".reader-area").scrollTop > 100'), "Opening continuous view did not retain page 2.");
  await evaluate('document.querySelector(".reader-area").scrollTop = 0');
  await poll(() => evaluate('document.querySelector(".reader-tools input").value === "1"'), "Scrolling did not update the current page.");
  await click("Next page", true);
  await poll(() => evaluate('document.querySelector(".reader-tools input").value === "2" && document.querySelector(".reader-area").scrollTop > 100'), "Next did not scroll to page 2.");
  await selectOption('[aria-label="Page view"]', "page");
  await selectOption(".reader-zoom select", "width");
  await poll(() => evaluate(`(() => {
    const canvas = document.querySelector(${JSON.stringify(pageCanvas)});
    const area = document.querySelector(".reader-area");
    return canvas && canvas.getBoundingClientRect().width > area.clientWidth * 0.85;
  })()`), "Fit Width did not fill the reader horizontally.");
  await key("f", "KeyF", 70, 2);
  await poll(() => evaluate('document.activeElement?.getAttribute("aria-label") === "Find in PDF"'), "Find did not receive keyboard focus.");
  await command("Input.insertText", { text: "Input marker." });
  await click("Search");
  await poll(() => evaluate('document.querySelector(".reader-find [role=status]")?.textContent === "1 of 1" && Boolean(document.querySelector(".reader-highlights .current"))'), "Find did not highlight the matching text.");
  await click("Close Find", true);
  await key("Escape", "Escape", 27);
  await poll(() => evaluate('!document.querySelector(".reader[open]")'), "Escape did not close the reader.");
  await click("Preview PDF");
  await poll(() => evaluate('document.querySelector(".reader-tools input")?.value === "2"'), "The reader did not reopen at the last page.");
  await key("Escape", "Escape", 27);
  await poll(() => evaluate('!document.querySelector(".reader[open]")'), "The restored reader did not close.");
  await openTool("Split PDF");
  await click("Split PDF");
  await nativeDialog(app.pid);
  await waitForResult("Split PDF");
  const folder = join(directory, "merged-split");
  for (const name of ["part-001.pdf", "part-002.pdf"]) {
    const part = join(folder, name);
    await execute(qpdf, ["--check", part]);
    const count = await execute(qpdf, ["--show-npages", part]);
    assert.equal(Number(count.stdout.trim()), 1);
  }

  async function fill(placeholder, value) {
    await evaluate(`(() => {
      const field = document.querySelector(${JSON.stringify(`input[placeholder="${placeholder}"]`)});
      field.focus();
      field.select();
    })()`);
    await command("Input.insertText", { text: value });
  }

  await switchTool("Remove pages");
  await fill("1, 3-5", "2");
  const remaining = join(directory, "remaining.pdf");
  await save("Remove pages", remaining, 1);
  const remainingQdf = join(directory, "remaining.qdf");
  await execute(qpdf, ["--qdf", "--stream-data=uncompress", remaining, remainingQdf]);
  const remainingText = await readFile(remainingQdf, "latin1");
  assert(remainingText.includes("Second marker.") && !remainingText.includes("Input marker."));

  await switchTool("Reorder pages");
  await fill("3, 1, 2", "2, 1");
  const reordered = join(directory, "reordered.pdf");
  await save("Reorder pages", reordered, 2);
  const reorderedQdf = join(directory, "reordered.qdf");
  await execute(qpdf, ["--qdf", "--stream-data=uncompress", reordered, reorderedQdf]);
  const reorderedText = await readFile(reorderedQdf, "latin1");
  const reorderedInput = reorderedText.indexOf("Input marker.");
  assert(reorderedInput >= 0 && reorderedText.indexOf("Second marker.") > reorderedInput);

  await switchTool("Rotate pages");
  await evaluate(`(() => {
    const mode = document.querySelector(".editor-fields select");
    mode.value = "range";
    mode.dispatchEvent(new Event("change", { bubbles: true }));
  })()`);
  await fill("1, 3-5", "2");
  const rotated = join(directory, "rotated.pdf");
  await save("Rotate selected pages", rotated, 2);
  const rotationData = await execute(qpdf, ["--json=2", "--json-key=pages", "--json-key=qpdf", rotated]);
  const rotation = JSON.parse(rotationData.stdout);
  assert.deepEqual(
    rotation.pages.map((page) => rotation.qpdf[1][`obj:${page.object}`].value["/Rotate"] ?? 0),
    [0, 90],
  );

  await switchTool("Crop PDF");
  const cropSurface = await poll(() => evaluate(`(() => {
    const canvas = document.querySelector(".crop-paper canvas:not([hidden])");
    if (!canvas) return null;
    const surface = document.querySelector(".crop-surface");
    surface.scrollIntoView({ block: "center" });
    const { x, y, width, height } = surface.getBoundingClientRect();
    return { x, y, width, height };
  })()`), "Crop preview did not render.");
  const startX = cropSurface.x + cropSurface.width / 4;
  const startY = cropSurface.y + cropSurface.height / 4;
  const endX = startX + cropSurface.width / 2;
  const endY = startY + cropSurface.height / 2;
  await command("Input.dispatchMouseEvent", { type: "mousePressed", x: startX, y: startY, button: "left", buttons: 1, clickCount: 1 });
  await command("Input.dispatchMouseEvent", { type: "mouseMoved", x: endX, y: endY, button: "left", buttons: 1 });
  await command("Input.dispatchMouseEvent", { type: "mouseReleased", x: endX, y: endY, button: "left", buttons: 0, clickCount: 1 });
  await poll(() => evaluate('Number(document.querySelector(".crop-options input").value) > 0'), "Dragging did not set crop margins.");
  const cropped = join(directory, "cropped.pdf");
  await save("Crop pages", cropped, 2);
  const cropData = JSON.parse((await execute(qpdf, ["--json=2", "--json-key=pages", "--json-key=qpdf", cropped])).stdout);
  for (const page of cropData.pages) {
    const crop = cropData.qpdf[1][`obj:${page.object}`].value["/CropBox"];
    assert(crop.every((edge, i) => Math.abs(edge - [153, 198, 459, 594][i]) < 3), `Unexpected crop box ${crop}`);
  }

  await switchTool("Resize PDF Pages");
  const resized = join(directory, "resized.pdf");
  await save("Resize pages", resized, 2);
  const resizeData = JSON.parse((await execute(qpdf, ["--json=2", "--json-key=pages", "--json-key=qpdf", resized])).stdout);
  for (const page of resizeData.pages) {
    const box = resizeData.qpdf[1][`obj:${page.object}`].value["/MediaBox"];
    assert(box.every((edge, i) => Math.abs(edge - [8.36, -24.945, 603.64, 816.945][i]) < 0.001), `Unexpected page size ${box}`);
  }

  await switchTool("Duplicate pages");
  await fill("1, 3-5", "2");
  await save("Duplicate selected pages", join(directory, "duplicated.pdf"), 3);

  await changeFiles(`"${input}" "${second}"`);
  const insertBase = await poll(
    () => evaluate('document.querySelectorAll("ol li").length === 2 && document.querySelector("ol li span").textContent'),
    "The base and source PDFs did not reach the workspace.",
  );
  if (insertBase === "second.pdf") await click("Move second.pdf down", true);
  await openTool("Insert pages");
  const inserted = join(directory, "inserted.pdf");
  await save("Insert pages", inserted, 2);
  const insertedQdf = join(directory, "inserted.qdf");
  await execute(qpdf, ["--qdf", "--stream-data=uncompress", inserted, insertedQdf]);
  const insertedText = await readFile(insertedQdf, "latin1");
  assert(insertedText.indexOf("Second marker.") >= 0 && insertedText.indexOf("Input marker.") > insertedText.indexOf("Second marker."));

  await changeFiles(merged);
  await openTool("Reorder pages");
  await click("Show thumbnails");
  await poll(async () => {
    const previewError = await evaluate(`document.querySelector('[aria-label="PDF thumbnail order"] [role=alert]')?.textContent`);
    assert(!previewError, previewError);
    return evaluate(`(() => {
      const canvases = [...document.querySelectorAll('[aria-label="PDF thumbnail order"] canvas:not([hidden])')];
      return canvases.length === 2 && canvases.every((canvas) => {
        const pixels = canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height).data;
        return pixels.some((value, index) => index % 4 === 3 && value > 0 && pixels[index - 1] < 200);
      });
    })()`);
  }, "The two PDF thumbnails did not render.");
  await evaluate(`(() => {
    const [first, second] = document.querySelectorAll('[aria-label="PDF thumbnail order"] [draggable="true"]');
    const dataTransfer = new DataTransfer();
    const options = { bubbles: true, cancelable: true, dataTransfer };
    second.dispatchEvent(new DragEvent("dragstart", options));
    first.dispatchEvent(new DragEvent("dragover", options));
    first.dispatchEvent(new DragEvent("drop", options));
    second.dispatchEvent(new DragEvent("dragend", options));
  })()`);
  await poll(
    () => evaluate(`document.querySelector('[aria-label="PDF thumbnail order"] li')?.dataset.page === "2"`),
    "Dragging the second thumbnail did not change the page order.",
  );
  const visual = join(directory, "thumbnails-reordered.pdf");
  await save("Save thumbnail order", visual, 2);
  const visualQdf = join(directory, "thumbnails-reordered.qdf");
  await execute(qpdf, ["--qdf", "--stream-data=uncompress", visual, visualQdf]);
  const visualText = await readFile(visualQdf, "latin1");
  assert(visualText.indexOf("Input marker.") >= 0 && visualText.indexOf("Second marker.") > visualText.indexOf("Input marker."));

  await switchTool("Insert blank pages");
  await evaluate(`(() => {
    const orientation = [...document.querySelectorAll(".editor-fields select")]
      .find((select) => [...select.options].some((option) => option.value === "landscape"));
    orientation.value = "landscape";
    orientation.dispatchEvent(new Event("change", { bubbles: true }));
  })()`);
  const blank = join(directory, "with-blank-page.pdf");
  await save("Insert blank pages", blank, 3);
  const blankData = await execute(qpdf, ["--json=2", "--json-key=pages", "--json-key=qpdf", blank]);
  const blankDocument = JSON.parse(blankData.stdout);
  assert.deepEqual(blankDocument.pages[0].contents, []);
  const blankPage = blankDocument.qpdf[1][`obj:${blankDocument.pages[0].object}`].value;
  assert.deepEqual(blankPage["/MediaBox"], [0, 0, 841.89, 595.28]);

  await switchTool("Reverse pages");
  const reversed = join(directory, "reversed.pdf");
  await save("Reverse all pages", reversed, 2);
  const reversedQdf = join(directory, "reversed.qdf");
  await execute(qpdf, ["--qdf", "--stream-data=uncompress", reversed, reversedQdf]);
  const reversedText = await readFile(reversedQdf, "latin1");
  const reversedInput = reversedText.indexOf("Input marker.");
  assert(reversedInput >= 0 && reversedText.indexOf("Second marker.") > reversedInput);

  await click("Clear");
  await poll(() => evaluate('document.querySelector(".intake-button")?.textContent === "Choose PDFs" && !document.querySelector(".source-list")'), "Clear did not empty the source list.");
  await click("Back to tools");
  await openTool("Images to PDF");
  function bitmap(width, height) {
    const stride = Math.ceil(width * 3 / 4) * 4;
    const bytes = Buffer.alloc(54 + stride * height);
    bytes.write("BM");
    bytes.writeUInt32LE(bytes.length, 2);
    bytes.writeUInt32LE(54, 10);
    bytes.writeUInt32LE(40, 14);
    bytes.writeUInt32LE(width, 18);
    bytes.writeUInt32LE(height, 22);
    bytes.writeUInt16LE(1, 26);
    bytes.writeUInt16LE(24, 28);
    bytes.writeUInt32LE(stride * height, 34);
    bytes.fill(58, 54);
    return bytes;
  }
  const smallImage = join(directory, "small.bmp");
  const wideImage = join(directory, "wide.bmp");
  await writeFile(smallImage, bitmap(10, 20));
  await writeFile(wideImage, bitmap(30, 20));
  await click("Choose images");
  await nativeDialog(app.pid, `"${smallImage}" "${wideImage}"`);
  const firstImage = await poll(() => evaluate('document.querySelectorAll(".source-list li").length === 2 && document.querySelector(".filename").textContent'), "Images did not reach the source list.");
  if (firstImage === "small.bmp") await click("Move small.bmp down", true);
  const imageOutput = join(directory, "images.pdf");
  await save("Create PDF", imageOutput, 2);
  const imageData = JSON.parse((await execute(qpdf, ["--json=2", "--json-key=pages", imageOutput])).stdout);
  assert.deepEqual(imageData.pages.map(page => page.images[0].width), [30, 10]);
  await click("Use saved PDF");
  await click("Preview PDF");
  await poll(() => evaluate('Boolean(document.querySelector(".reader-area canvas:not([hidden])"))'), "The generated PDF did not render in the reader.");
  await key("Escape", "Escape", 27);

  await click("Clear");
  await openTool("HTML, Markdown & Text to PDF");
  const markdown = join(directory, "document.md");
  const markdownSource = "# Document export\n\n```mermaid\nflowchart LR\n  Draft --> Export\n```\n";
  await writeFile(markdown, markdownSource);
  await click("Choose document");
  await nativeDialog(app.pid, markdown);
  await click("Preview layout");
  await poll(() => evaluate('Boolean(document.querySelector(".reader-area canvas:not([hidden])"))'), "The document layout preview did not render.", 35_000);
  assert(await evaluate('!document.querySelector(".reader[open]").closest("form")'), "Preview controls shared the export form.");
  await key("Escape", "Escape", 27);
  await poll(() => evaluate('!document.querySelector(".reader[open]")'), "The export preview did not close.");
  const documentPdf = join(directory, "document.pdf");
  await save("Export PDF", documentPdf, 1);
  await click("Use saved PDF");
  await click("Preview PDF");
  await poll(() => evaluate('Boolean(document.querySelector(".reader-area canvas:not([hidden])"))'), "The exported document did not render in the reader.");
  assert.equal(await readFile(markdown, "utf8"), markdownSource);
  await key("Escape", "Escape", 27);
  await openTool("Add Text to PDF");
  await poll(() => evaluate('Boolean(document.querySelector(".placement-paper canvas:not([hidden])"))'), "Text placement preview did not render.");
  assert(await evaluate('Boolean(document.querySelector(".workspace-filmstrip") && document.querySelector(".workspace-settings"))'), "The placement workspace did not show its thumbnails and settings.");
  await evaluate(`document.querySelector('[aria-label="Placement preview"]').focus()`);
  await key("ArrowRight", "ArrowRight", 39);
  await poll(() => evaluate('[...document.querySelectorAll(".placement-fields label")].find(label => label.textContent.includes("From left")).querySelector("input").value === "51"'), "Arrow keys did not move the placement.");
  await click("Undo position");
  await poll(() => evaluate('[...document.querySelectorAll(".placement-fields label")].find(label => label.textContent.includes("From left")).querySelector("input").value === "50"'), "Undo did not restore the keyboard move.");
  await evaluate('document.querySelector(".placement-text textarea").focus()');
  await command("Input.insertText", { text: "Placed from the desktop" });
  await evaluate('document.querySelector(".crop-surface").scrollIntoView({ block: "center" })');
  const textTarget = await evaluate(`(() => {
    const box = document.querySelector(".crop-surface").getBoundingClientRect();
    return { x: box.x + box.width * 0.43, y: box.y + box.height * 0.64 };
  })()`);
  await command("Input.dispatchMouseEvent", { type: "mousePressed", ...textTarget, button: "left", clickCount: 1 });
  await command("Input.dispatchMouseEvent", { type: "mouseReleased", ...textTarget, button: "left", clickCount: 1 });
  await poll(() => evaluate('Math.abs(parseFloat(document.querySelector(".placed-item").style.left) - 43) < 1'), "Clicking the preview did not move the text.");
  await click("Undo position");
  assert.equal(await evaluate('document.querySelector(".placed-item").style.left'), "50%");
  await save("Save PDF copy", join(directory, "placed-text.pdf"), 1);
  await click("Use saved PDF");
  await openTool("Add Image to PDF");
  const photo = join(directory, "photo.png");
  const photoData = await evaluate(`(() => {
    const canvas = document.createElement("canvas");
    canvas.width = 60; canvas.height = 30;
    const context = canvas.getContext("2d");
    context.fillStyle = "#e91a28"; context.fillRect(0, 0, 60, 30);
    return canvas.toDataURL().split(",")[1];
  })()`);
  await writeFile(photo, Buffer.from(photoData, "base64"));
  const { root } = await command("DOM.getDocument");
  const { nodeId } = await command("DOM.querySelector", { nodeId: root.nodeId, selector: 'input[type="file"]' });
  assert(nodeId, "The image input must be available");
  await command("DOM.setFileInputFiles", { nodeId, files: [photo] });
  await save("Save PDF copy", join(directory, "placed-photo.pdf"), 1);
  await click("Use saved PDF");
  await openTool("Add Image to PDF");
  await selectOption(".editor-fields select", "signature");
  await evaluate('document.querySelector(".signature-pad canvas").scrollIntoView({ block: "center" })');
  const ink = await evaluate(`(() => {
    const box = document.querySelector(".signature-pad canvas").getBoundingClientRect();
    return [[0.15,0.65],[0.35,0.25],[0.47,0.7],[0.70,0.32]].map(
      ([x,y]) => ({ x: box.x + box.width * x, y: box.y + box.height * y }));
  })()`);
  await command("Input.dispatchMouseEvent", { type: "mousePressed", ...ink[0], button: "left", clickCount: 1 });
  for (const point of ink.slice(1)) {
    await command("Input.dispatchMouseEvent", { type: "mouseMoved", ...point, button: "left", buttons: 1 });
  }
  await command("Input.dispatchMouseEvent", { type: "mouseReleased", ...ink.at(-1), button: "left", clickCount: 1 });
  await click("Use signature");
  await save("Save PDF copy", join(directory, "placed-signature.pdf"), 1);
  await click("Use saved PDF");
  await click("Preview PDF");
  await poll(() => evaluate('Boolean(document.querySelector(".reader-area canvas:not([hidden])"))'), "The signed copy did not render in the reader.");
  await key("Escape", "Escape", 27);

  if (process.env.BYTECRAFT_POPPLER) {
    for (const [suffix, name] of [["jpg", "JPG"], ["png", "PNG"], ["webp", "WebP"]]) {
      if (suffix === "webp" && !process.env.BYTECRAFT_CWEBP) continue;
      await openTool(`PDF to ${name}`);
      await click(`Export ${name} pages`);
      await nativeDialog(app.pid);
      await waitForResult(name);
      const exported = join(directory, `placed-signature-${suffix}`);
      assert.deepEqual(await readdir(exported), [`page-0001.${suffix}`]);
      await click("Back to tools");
    }

    await openTool("PDF to Text");
    await click("Save text file");
    const textExport = join(directory, "converted.txt");
    await nativeDialog(app.pid, textExport);
    await waitForResult("Text export");
    assert.match(await readFile(textExport, "utf8"), /Placed from the desktop/);
    await click("Back to tools");

    await openTool("Extract PDF Images");
    await click("Extract images");
    await nativeDialog(app.pid);
    await waitForResult("Extract PDF Images");
    assert((await readdir(join(directory, "placed-signature-images"))).some((name) => name.endsWith(".png")));
    await click("Back to tools");
  }

  if (process.env.BYTECRAFT_SOFFICE) {
    const flat = join(directory, "office.fodt");
    await writeFile(flat, `<?xml version="1.0" encoding="UTF-8"?>
      <office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
        xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
        office:version="1.2" office:mimetype="application/vnd.oasis.opendocument.text">
        <office:body><office:text><text:p>Native Office conversion marker</text:p></office:text></office:body>
      </office:document>`);
    const { pathToFileURL } = await import("node:url");
    const profile = pathToFileURL(join(directory, "fixture-profile")).href;
    await execute(process.env.BYTECRAFT_SOFFICE, [`-env:UserInstallation=${profile}`, "--headless", "--convert-to", "odt", "--outdir", directory, flat]);
    await click("Clear");
    await openTool("Office to PDF");
    await click("Choose Office document");
    await nativeDialog(app.pid, join(directory, "office.odt"));
    await save("Export PDF", join(directory, "office-export.pdf"), 1);
    await click("Use saved PDF");
    await click("Preview PDF");
    await poll(() => evaluate('Boolean(document.querySelector(".reader-area canvas:not([hidden])"))'), "The Office export did not render in the reader.");
  }



  if (await evaluate('Boolean(document.querySelector(".reader[open]"))')) {
    await key("Escape", "Escape", 27);
  }
  async function replaceField(selector, value) {
    await poll(() => evaluate(`Boolean(document.querySelector(${JSON.stringify(selector)}))`), "The requested field did not render.");
    await evaluate(`(() => {
      const input = document.querySelector(${JSON.stringify(selector)});
      input.focus();
      input.select();
    })()`);
    await command("Input.insertText", { text: value });
  }

  await openTool("Add Text Watermark");
  await replaceField(".editor-panel textarea", "Desktop text watermark");
  await save("Save PDF copy", join(directory, "text-watermark.pdf"), 1);
  await switchTool("Add Image Watermark");
  const watermarkRoot = (await command("DOM.getDocument")).root;
  const watermarkId = (await command("DOM.querySelector", { nodeId: watermarkRoot.nodeId, selector: 'input[type="file"]' })).nodeId;
  assert(watermarkId, "The image watermark file field was unavailable");
  await command("DOM.setFileInputFiles", { nodeId: watermarkId, files: [photo] });
  await save("Save PDF copy", join(directory, "image-watermark.pdf"), 1);
  await switchTool("Add Page Numbers");
  await save("Save PDF copy", join(directory, "page-number.pdf"), 1);
  await switchTool("Header & Footer");
  await replaceField(".editor-panel textarea", "Desktop header");
  await replaceField(".editor-panel label:nth-of-type(3) textarea", "Desktop footer {page}/{pages}");
  await save("Save PDF copy", join(directory, "header-footer.pdf"), 1);
  await switchTool("PDF Metadata Manager");
  await replaceField(".editor-panel fieldset label:first-child input", "Desktop Metadata Title");
  const savedMetadata = join(directory, "metadata-updated.pdf");
  await save("Save PDF copy", savedMetadata, 1);
  const metadata = await execute(qpdf, ["--json=2", "--json-key=qpdf", savedMetadata]);
  assert.match(metadata.stdout, /Desktop Metadata Title/);

  await switchTool("Protect PDF");
  await replaceField('.editor-panel input[autocomplete="new-password"]', "desktop opening password");
  await replaceField('.editor-panel label:nth-of-type(2) input', "desktop owner password");
  const secured = join(directory, "secured.pdf");
  await click("Save protected copy");
  await nativeDialog(app.pid, secured);
  await waitForResult("Protect PDF");
  assert(!await evaluate('Boolean([...document.querySelectorAll("button")].find(button => button.textContent === "Use saved PDF"))'));
  await execute(qpdf, ["--requires-password", secured]);
  await click("Clear");
  await click("Back to tools");
  await openTool("Unlock PDF");
  await click("Choose PDFs");
  await nativeDialog(app.pid, secured);
  await replaceField('.editor-panel input[autocomplete="current-password"]', "desktop opening password");
  await save("Save unlocked copy", join(directory, "unlocked.pdf"), 1);

  await changeFiles(join(directory, "text-watermark.pdf"));
  await openTool("Remove Watermark");
  const removed = join(directory, "watermark-removed.pdf");
  await save("Save PDF copy", removed, 1);
  const watermarkObjects = await execute(qpdf, ["--json=2", "--json-key=qpdf", removed]);
  assert(!watermarkObjects.stdout.includes("/ByteCraftWatermark"));

  await changeFiles(resolve("crates/bytecraft-core/tests/fixtures/simple-form.pdf"));
  await openTool("Fill & Sign");
  await poll(() => evaluate('Boolean(document.querySelector(".editor-fields input[type=checkbox]"))'), "The PDF form fields did not load.");
  await replaceField(".editor-fields input:not([type=checkbox])", "Desktop form value");
  await evaluate('document.querySelector(".editor-fields input[type=checkbox]").click()');
  const filled = join(directory, "filled.pdf");
  await save("Save filled copy", filled, 1);
  assert.match((await execute(qpdf, ["--json=2", "--json-key=acroform", filled])).stdout, /Desktop form value/);

  await changeFiles(input);
  await openTool("Permanent Redaction");
  await click("Add mark");
  await poll(() => evaluate('document.querySelector(".redaction-list")?.textContent.includes("Page 1 · Mark 1")'), "A precise redaction mark did not appear in the review list.");
  const redacted = join(directory, "reviewed-redaction.pdf");
  await save("Save redacted copy", redacted, 1);
  const inspection = await execute(qpdf, ["--qdf", "--stream-data=uncompress", redacted, join(directory, "redacted.qdf")]);
  assert.equal(inspection.stderr.trim(), "");
  assert(!(await readFile(join(directory, "redacted.qdf"))).includes("Input marker."));
  assert.deepEqual(await readFile(input), original);
  assert.deepEqual(await readFile(second), secondOriginal);
  console.log(`Desktop native dialogs, PDF jobs and thumbnail drag-and-drop passed (${original.length} → ${output.length} bytes).`);
} finally {
  socket?.close();
  app.kill();
  await closed;
  await rm(directory, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }).catch((error) => {
    console.warn(`Could not remove the smoke-test workspace: ${error.code}`);
  });
}
