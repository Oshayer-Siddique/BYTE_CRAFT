#!/usr/bin/env python3
"""Compare QPDF zlib and Zopfli using deterministic, generated PDFs on Linux."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import tempfile
import time
import zlib


COMPRESSION_OPTIONS = (
    "--object-streams=generate",
    "--recompress-flate",
    "--compression-level=9",
    "--deterministic-id",
)


def stream(data, attributes=b""):
    return (
        b"<< /Length %d %s >>\nstream\n" % (len(data), attributes)
        + data
        + b"\nendstream"
    )


def write_pdf(path, content, image=None, page_size=(612, 792)):
    resources = b"<< /Font << /F1 5 0 R >>"
    if image is not None:
        resources += b" /XObject << /Scan 6 0 R >>"
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        (b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 %d %d] "
         b"/Contents 4 0 R /Resources " % page_size) + resources + b" >> >>",
        stream(content),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    ]
    if image is not None:
        objects.append(image)

    pdf = bytearray(b"%PDF-1.4\n")
    offsets = []
    for number, obj in enumerate(objects, start=1):
        offsets.append(len(pdf))
        pdf.extend(b"%d 0 obj\n" % number + obj + b"\nendobj\n")
    xref = len(pdf)
    pdf.extend(b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1))
    for offset in offsets:
        pdf.extend(b"%010d 00000 n \n" % offset)
    pdf.extend(b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n"
               % (len(objects) + 1, xref))
    path.write_bytes(pdf)


def write_fixtures(directory):
    text = directory / "text-and-vector.pdf"
    lines = [
        f"BT /F1 8 Tf 32 {740 - row * 12} Td "
        f"(Item {row:03d}  Reference {row * 381:07d}  PDF compression benchmark) Tj ET\n"
        f"32 {737 - row * 12} m 500 {737 - row * 12} l S\n"
        for row in range(55)
    ]
    write_pdf(text, "".join(lines).encode("ascii"))

    width, height = 512, 768
    mono = directory / "bitonal-scan.pdf"
    bits = bytes(
        0xFF if y % 17 < 9 and ((x * 13 + y // 17) % 19) < 14 else 0x00
        for y in range(height)
        for x in range(width // 8)
    )
    color = directory / "color-scan.pdf"
    rgb = bytes(
        component
        for y in range(height)
        for x in range(width)
        for component in (
            (x + y // 3 + ((x * y) % 23)) & 255,
            (x // 3 + y + ((x * y) % 15)) & 255,
            (x // 2 + y // 2 + ((x * y) % 11)) & 255,
        )
    )
    for path, pixels, depth, colorspace in (
        (mono, bits, 1, b"DeviceGray"),
        (color, rgb, 8, b"DeviceRGB"),
    ):
        image = stream(
            zlib.compress(pixels, level=6),
            b"/Type /XObject /Subtype /Image /Filter /FlateDecode "
            b"/Width %d /Height %d /BitsPerComponent %d /ColorSpace /%s"
            % (width, height, depth, colorspace),
        )
        write_pdf(path, b"q 512 0 0 768 25 10 cm /Scan Do Q\n", image)
    return [text, mono, color]


def command(qpdf, *args, mode="disabled"):
    return [qpdf, *args], dict(os.environ, QPDF_ZOPFLI=mode)


def run(qpdf, *args, mode="disabled"):
    args, env = command(qpdf, *args, mode=mode)
    return subprocess.run(args, env=env, check=True, capture_output=True, timeout=180).stdout


def stream_fingerprints(qpdf, path):
    document = json.loads(run(qpdf, "--json=2", "--json-key=pages", path))
    hashes = []
    for page in document["pages"]:
        references = page["contents"] + [image["object"] for image in page["images"]]
        streams = []
        for reference in references:
            match = re.fullmatch(r"(\d+) (\d+) R", reference)
            if match is None:
                raise ValueError(f"unexpected stream reference: {reference}")
            object_id = ",".join(match.groups())
            data = run(qpdf, f"--show-object={object_id}", "--filtered-stream-data", path)
            streams.append(hashlib.sha256(data).hexdigest())
        hashes.append(streams)
    return hashes


def measure(qpdf, source, destination, rss_file, mode, repeats):
    timings = []
    rss = []
    for _ in range(repeats):
        args, env = command(qpdf, *COMPRESSION_OPTIONS, source, destination, mode=mode)
        started = time.monotonic()
        subprocess.run(
            ["/usr/bin/time", "-f", "%M", "-o", rss_file, *args],
            env=env, check=True, timeout=180,
        )
        timings.append(time.monotonic() - started)
        rss.append(int(rss_file.read_text().strip()))
    return {
        "bytes": destination.stat().st_size,
        "median_seconds": round(statistics.median(timings), 4),
        "peak_rss_kib": max(rss),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("qpdf", type=Path, help="path to a Zopfli-enabled QPDF executable")
    parser.add_argument("--repeats", type=int, default=3)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be at least 1")

    qpdf = args.qpdf.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="bytecraft-pdf-benchmark-") as temp:
        directory = Path(temp)
        sources = write_fixtures(directory)
        optimized = directory / "already-deflated.pdf"
        run(qpdf, *COMPRESSION_OPTIONS, sources[0], optimized)
        sources.append(optimized)
        candidate = directory / "candidate.pdf"
        rss_file = directory / "rss.txt"
        report = {
            "qpdf": run(qpdf, "--version").decode().splitlines()[0],
            "repeats": args.repeats,
            "fixtures": [],
        }

        for source in sources:
            expected = stream_fingerprints(qpdf, source)
            fixture = {"name": source.stem, "input_bytes": source.stat().st_size}
            for label, mode in (("zlib", "disabled"), ("zopfli", "force")):
                fixture[label] = measure(qpdf, source, candidate, rss_file, mode, args.repeats)
                run(qpdf, "--check", candidate)
                if stream_fingerprints(qpdf, candidate) != expected:
                    raise RuntimeError(f"{label} changed streams in {source.name}")
            report["fixtures"].append(fixture)

    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
