#!/usr/bin/env python3
"""Compare lossless PDF image filters on generated or local 1-bit scans."""

import argparse
from io import BytesIO
import json
from pathlib import Path
import random
import statistics
import subprocess
import tempfile
import time
import zlib

from PIL import Image, ImageDraw, features

from benchmark_pdf_compression import run, stream, write_pdf


WIDTH, HEIGHT = 612, 792
IMAGE_ATTRIBUTES = (
    b"/Type /XObject /Subtype /Image /Width %d /Height %d "
    b"/BitsPerComponent 1 /ColorSpace /DeviceGray "
)


def fixtures():
    text = Image.new("1", (WIDTH, HEIGHT), 1)
    drawing = ImageDraw.Draw(text)
    for index, y in enumerate(range(35, 760, 14)):
        drawing.text(
            (32, y), f"{index:03d}  ByteCraft scan benchmark  Reference {index * 381:06d}", fill=0
        )

    form = Image.new("1", (WIDTH, HEIGHT), 1)
    drawing = ImageDraw.Draw(form)
    for y in range(72, 722, 65):
        drawing.rectangle((35, y, 570, y + 60), outline=0)
        drawing.line((215, y, 215, y + 60), fill=0)
        drawing.text((45, y + 15), "Document reference", fill=0)

    noisy = text.copy()
    rng = random.Random(390)
    for _ in range(4500):
        noisy.putpixel((rng.randrange(WIDTH), rng.randrange(HEIGHT)), 0)

    halftone = Image.new("L", (WIDTH, HEIGHT))
    halftone.putdata(
        [((x * 3 + y * 2) & 255) for y in range(HEIGHT) for x in range(WIDTH)]
    )
    return {
        "text_scan": text,
        "clean_form": form,
        "noisy_text_scan": noisy,
        "dithered_halftone": halftone.convert("1"),
    }


def group4(image):
    tiff = BytesIO()
    width, height = image.size
    image.save(tiff, format="TIFF", compression="group4", strip_size=width * height)
    with Image.open(tiff) as encoded:
        tags = encoded.tag_v2
        (offset,) = tags[273]
        (length,) = tags[279]
        if tags[259] != 4 or tags[262] != 1 or tags.get(266, 1) != 1 or tags.get(293, 0) != 0:
            raise ValueError("unexpected Group 4 TIFF strip encoding")
        decode = b"/Filter /CCITTFaxDecode /DecodeParms << /K -1 /Columns %d /Rows %d /BlackIs1 true >>" % image.size
        data = tiff.getbuffer()[offset:offset + length].tobytes()
        return data, decode


def decode(pdfimages, path, directory):
    prefix = directory / "decoded"
    subprocess.run([pdfimages, path, prefix], check=True, timeout=30)
    with Image.open(directory / "decoded-000.pbm") as image:
        return image.convert("1")


def benchmark(qpdf, jbig2, pdfimages, directory, repeats, scans):
    records = []
    for name, image in scans:
        pbm = directory / "scan.pbm"
        image.save(pbm)
        codecs = {
            "deflate": lambda: (zlib.compress(image.tobytes(), 9), b"/Filter /FlateDecode"),
            "ccitt_group4": lambda: group4(image),
            "jbig2_generic": lambda: (
                subprocess.check_output([jbig2, "-p", pbm], timeout=30),
                b"/Filter /JBIG2Decode",
            ),
        }
        result = {"scan": name, "pixels": image.size}
        for codec, encode in codecs.items():
            timings = []
            for _ in range(repeats):
                started = time.perf_counter()
                data, filter_settings = encode()
                timings.append(time.perf_counter() - started)
            path = directory / f"{codec}.pdf"
            draw = b"q %d 0 0 %d 0 0 cm /Scan Do Q\n" % image.size
            attributes = IMAGE_ATTRIBUTES % image.size
            write_pdf(path, draw, stream(data, attributes + filter_settings), page_size=image.size)
            run(qpdf, "--check", path)
            rendered = decode(pdfimages, path, directory)
            if rendered.size != image.size or rendered.tobytes() != image.tobytes():
                raise RuntimeError(f"{name}: {codec} changed pixels")
            result[codec] = {
                "stream_bytes": len(data),
                "pdf_bytes": path.stat().st_size,
                "median_ms": round(statistics.median(timings) * 1000, 3),
            }
        records.append(result)
    return records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for tool in ("qpdf", "jbig2", "pdfimages"):
        parser.add_argument(tool, type=Path, help=f"path to {tool}")
    parser.add_argument("--repeats", type=int, default=3)
    parser.add_argument("--scan", action="append", type=Path, help="local 1-bit scan image to measure")
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be at least 1")
    if args.scan:
        scans = []
        for path in args.scan:
            with Image.open(path) as image:
                if image.mode != "1":
                    parser.error(f"{path.name} must already be a 1-bit image")
                scans.append((path.stem, image.copy()))
    else:
        scans = fixtures().items()

    with tempfile.TemporaryDirectory(prefix="bytecraft-bitonal-") as tmp:
        report = {
            "libtiff": features.version_codec("libtiff"),
            "repeats": args.repeats,
            "fixtures": benchmark(
                args.qpdf.resolve(strict=True), args.jbig2.resolve(strict=True),
                args.pdfimages.resolve(strict=True), Path(tmp), args.repeats, scans,
            ),
        }
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
