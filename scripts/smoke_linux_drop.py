"""Exercise an external GTK file drag in an isolated X11 desktop (run inside Xvfb)."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

import gi
import pyatspi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GdkPixbuf, GLib, Gtk


def xdo(*args):
    return subprocess.check_output(["xdotool", *map(str, args)], text=True).strip()


def wait_for(read, message, timeout=15):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        while Gtk.events_pending():
            Gtk.main_iteration_do(False)
        try:
            value = read()
        except GLib.Error as error:
            if "application no longer exists" not in str(error).lower():
                raise
            value = None
        if value:
            return value
        time.sleep(0.04)
    raise RuntimeError(f"{message} Visible UI: {[text for text in document_text() if text][:100]}")


def document_text():
    """Read the desktop app's visible WebKit accessibility tree."""
    def visit(node):
        if node is None:
            return []
        text = [node.name or ""]
        if "Text" in node.get_interfaces():
            text.append(node.queryText().getText(0, -1))
        for child in node:
            text.extend(visit(child))
        return text

    for app in pyatspi.Registry.getDesktop(0):
        for window in app:
            if window and window.name == "ByteCraft":
                return visit(window)
    return []


def main():
    exe = Path(sys.argv[1]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="bytecraft-drop-") as directory:
        fixture = Path(directory) / "studio-source.pdf"
        subprocess.run(["qpdf", "--empty", str(fixture)], check=True)
        invalid = Path(directory) / "invalid.pdf"
        invalid.write_text("This file has a misleading extension.")
        image = Path(directory) / "studio-image.png"
        pixels = GdkPixbuf.Pixbuf.new(GdkPixbuf.Colorspace.RGB, False, 8, 12, 8)
        pixels.fill(0x4255BFFF)
        pixels.savev(str(image), "png", [], [])
        document = Path(directory) / "studio-document.txt"
        document.write_text("BMarkup can begin with the letters BM.", encoding="utf-8")
        paths = [fixture]
        source = Gtk.Window(title="ByteCraft drag source")
        source.set_default_size(170, 85)
        source.move(1030, 60)
        label = Gtk.Label(label="Drag PDF")
        box = Gtk.EventBox()
        box.add(label)
        box.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY)
        box.drag_source_add_uri_targets()
        dragging = False

        def set_dragging(_widget, _context, active):
            nonlocal dragging
            dragging = active

        box.connect("drag-begin", set_dragging, True)
        box.connect("drag-end", set_dragging, False)
        box.connect("drag-data-get", lambda widget, ctx, data, info, stamp:
                    data.set_uris([path.as_uri() for path in paths]))
        source.add(box)
        source.show_all()
        env = dict(os.environ, XDG_DATA_HOME=directory, XDG_CONFIG_HOME=directory)
        app = subprocess.Popen([str(exe)], env=env)
        try:
            def ready():
                text = document_text()
                return "Choose PDFs" in text and "File access requires the desktop app." not in text

            wait_for(ready, "PDF Studio did not become ready.")
            target = xdo("search", "--onlyvisible", "--name", "^ByteCraft$").splitlines()[0]
            handle = xdo("search", "--onlyvisible", "--name", "^ByteCraft drag source$").splitlines()[0]
            xdo("windowmove", target, 0, 0)
            xdo("windowmove", handle, 1030, 60)
            xdo("windowraise", handle)

            def drop():
                xdo("mousemove", "--window", handle, 80, 40)
                xdo("mousedown", 1)
                try:
                    xdo("mousemove", "--window", handle, 105, 40)
                    wait_for(lambda: dragging, "The source did not begin the GTK drag.")
                    for x, y in [(1050, 117), (990, 125), (850, 165), (650, 215)]:
                        xdo("mousemove", x, y)
                        until = time.monotonic() + 0.12
                        while time.monotonic() < until:
                            Gtk.main_iteration_do(False)
                            time.sleep(0.01)
                    wait_for(lambda: any("Drop to open PDFs" in text for text in document_text()),
                             "PDF Studio did not acknowledge the external drag.")
                finally:
                    xdo("mouseup", 1)
                wait_for(lambda: not dragging, "The source did not finish the GTK drag.")

            drop()
            wait_for(lambda: fixture.name in document_text(), "The dropped PDF was not selected.")
            assert "Change files" in document_text()
            paths.append(invalid)
            drop()
            wait_for(lambda: any("not a recognized PDF" in text for text in document_text()),
                     "The mixed drop did not report an invalid PDF.")
            assert fixture.name in document_text(), "A failed drop replaced the last selection."
            paths[:] = [image]
            drop()
            wait_for(lambda: image.name in document_text(), "The dropped image was not selected.")
            tools = document_text()
            assert any("Images to PDF" in text for text in tools), "The image conversion tool was not offered."
            assert not any("Merge PDFs" in text for text in tools), "A PDF-only tool was offered for images."
            paths[:] = [document]
            drop()
            wait_for(lambda: document.name in document_text(), "The dropped text document was not selected.")
            tools = document_text()
            assert any("HTML, Markdown & Text to PDF" in text for text in tools), "The document conversion tool was not offered."
            assert not any("Images to PDF" in text for text in tools), "The image tool was offered for text."
            print("Linux PDF, image, and document drops and atomic rejection of mixed inputs passed.")
        finally:
            app.terminate()
            app.wait(timeout=10)
            source.destroy()


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        if os.environ.get("GITHUB_ACTIONS") == "true":
            print(f"::error::{error}", flush=True)
        raise
