"""Figures that are pictures: their labels read by OCR (`ocr`, `full` extra only), and the
pictures with translated labels painted over.

A picture file (an included PNG or JPEG of a LaTeX paper) is measured in points at its own
resolution (72 dpi when it records none, as TeX shows it), so its labels have sizes like
those of a PDF figure. A figure region of a PDF paper is read from a render of the page.
"""

from pathlib import Path

import pypdfium2 as pdfium
from PIL import Image

from . import ocr
from .chars import Box
from .figures import FigureFile, FoundLabel, rooms_in, wrapped

IMAGE_SUFFIXES = {".png", ".jpg", ".jpeg"}
# Render scale for reading a figure region of a PDF page (about 216 dpi).
PAGE_SCALE = 3.0
# How far around a patch the page is rendered, so painting over sees the surroundings
# (in font sizes).
CONTEXT = 2.0


def is_image(path: Path) -> bool:
    return path.suffix.lower() in IMAGE_SUFFIXES


def _points_per_pixel(image: Image.Image) -> float:
    dpi = image.info.get("dpi")
    try:
        x = float(dpi[0]) if dpi else 72.0
    except (TypeError, ValueError, IndexError):
        x = 72.0
    return 72.0 / x if x > 1 else 1.0


def read_image(path: Path) -> FigureFile:
    """The labels of the picture at `path`, in points from its top left; none without OCR.

    Raises `OSError` if it is not a readable picture."""
    with Image.open(path) as opened:
        opened.load()
        image = opened.copy()
    unit = _points_per_pixel(image)
    width = round(image.width * unit, 2)
    height = round(image.height * unit, 2)
    if not ocr.available():
        return FigureFile(width, height, [], [])
    found = ocr.read(image)
    if not found:
        return FigureFile(width, height, [], [])
    cleaned = ocr.clean(image, [(f.box, f.size) for f in found])
    region = Box(0, 0, image.width, image.height)
    found = wrapped(found, cleaned, region, 1.0)
    rooms = rooms_in(cleaned, region, 1.0, found)
    scaled = [_scaled(f, unit, 0, 0) for f in found]
    rooms = [(round(b * unit, 2), round(a * unit, 2)) for b, a in rooms]
    return FigureFile(width, height, scaled, rooms)


def read_region(
    pdf: pdfium.PdfDocument, number: int, region: Box
) -> tuple[list[FoundLabel], list[tuple[float, float]]]:
    """The labels OCR reads in `region` of page `number` (from 1), in page points, with
    the free room beside each; none without OCR."""
    if not ocr.available() or region.width < 4 or region.height < 4:
        return [], []
    image = _render(pdf, number, region, PAGE_SCALE)
    found = ocr.read(image)
    if not found:
        return [], []
    cleaned = ocr.clean(image, [(f.box, f.size) for f in found])
    local = Box(0, 0, image.width, image.height)
    found = wrapped(found, cleaned, local, 1.0)
    rooms = rooms_in(cleaned, local, 1.0, found)
    unit = 1.0 / PAGE_SCALE
    labels = [_scaled(f, unit, region.x0, region.top) for f in found]
    return labels, [(round(b * unit, 2), round(a * unit, 2)) for b, a in rooms]


def _scaled(label: FoundLabel, unit: float, dx: float, dy: float) -> FoundLabel:
    b = label.box
    return FoundLabel(
        text=label.text,
        box=Box(
            round(dx + b.x0 * unit, 2),
            round(dy + b.top * unit, 2),
            round(dx + b.x1 * unit, 2),
            round(dy + b.bottom * unit, 2),
        ),
        size=round(label.size * unit, 2),
        rotation=label.rotation,
        align=label.align,
        base=round((dx if label.rotation in (90, 270) else dy) + label.base * unit, 2),
        lines=label.lines,
    )


def _render(pdf: pdfium.PdfDocument, number: int, region: Box, scale: float) -> Image.Image:
    page = pdf[number - 1]
    try:
        width = page.get_width()
        height = page.get_height()
        left = max(region.x0, 0)
        top = max(region.top, 0)
        right = min(region.x1, width)
        bottom = min(region.bottom, height)
        crop = (left, height - bottom, width - right, top)
        bitmap = page.render(scale=scale, crop=crop)  # pyright: ignore[reportArgumentType]
        return bitmap.to_pil().convert("RGB")
    finally:
        page.close()


def clean_image(source: Path, target: Path, boxes: list[tuple[Box, float]]) -> None:
    """Writes `source` (a picture) to `target` as PNG with `boxes` (points, with their font
    size in points) painted over. Raises `OSError` if it cannot be read or written."""
    with Image.open(source) as opened:
        opened.load()
        image = opened.copy()
    per_point = 1.0 / _points_per_pixel(image)
    pixel_boxes = [
        (
            Box(b.x0 * per_point, b.top * per_point, b.x1 * per_point, b.bottom * per_point),
            size * per_point,
        )
        for b, size in boxes
    ]
    painted = ocr.clean(image, pixel_boxes)
    target.parent.mkdir(parents=True, exist_ok=True)
    # The same resolution, so TeX shows the copy at the original's size.
    dpi = image.info.get("dpi")
    if dpi:
        painted.save(target, format="PNG", optimize=True, dpi=dpi)
    else:
        painted.save(target, format="PNG", optimize=True)


def page_patch(
    pdf: pdfium.PdfDocument, number: int, outer: Box, inner: Box, size: float, target: Path
) -> None:
    """Writes the `outer` area of page `number` as PNG with `inner` (a label's box, `size`
    its font size, both in page points) painted over from its surroundings."""
    margin = CONTEXT * size
    context = Box(outer.x0 - margin, outer.top - margin, outer.x1 + margin, outer.bottom + margin)
    image = _render(pdf, number, context, PAGE_SCALE)
    # Where the rendered area starts, as `_render` clips it to the page.
    x0 = max(context.x0, 0)
    y0 = max(context.top, 0)

    def px(box: Box) -> Box:
        return Box(
            (box.x0 - x0) * PAGE_SCALE,
            (box.top - y0) * PAGE_SCALE,
            (box.x1 - x0) * PAGE_SCALE,
            (box.bottom - y0) * PAGE_SCALE,
        )

    painted = ocr.clean(image, [(px(inner), size * PAGE_SCALE)])
    o = px(outer)
    cropped = painted.crop((int(o.x0), int(o.top), int(o.x1 + 0.999), int(o.bottom + 0.999)))
    target.parent.mkdir(parents=True, exist_ok=True)
    cropped.save(target, format="PNG", optimize=True)
