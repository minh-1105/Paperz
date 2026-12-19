"""The words drawn inside a figure: axis titles, legend entries, the boxes of a diagram.

They are read from the text objects of the page, including those inside form XObjects (an
included figure keeps its text there), with the position, size and rotation each has on the
page. Pieces on one line are joined, and only labels that are words are kept: numbers, ticks,
math, units and code-like names stay in the figure as they are.

`free_room` says how far each label may grow along its line without touching ink or another
label: the figure is rendered without its text (PDFium renders the objects in memory, so the
text is only taken off the copy in memory) and the free run beside each label is measured.

Coordinates are in points with the origin at the top left of the visible page, as in
`chars.py`.
"""

import ctypes
import math
import re
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Literal

import pypdfium2 as pdfium
import pypdfium2.raw as raw
from PIL import Image

from .chars import MATH_FONT, Box, _clean

# How deep included figures nest forms inside forms.
MAX_FORM_DEPTH = 4
# Pieces on one line closer than this many font sizes are one label.
JOIN_GAP = 0.6
# Labels with a translation shorter than this are not worth placing (points).
MIN_SIZE = 3.0
# A pixel darker than this (0–255, any channel) is ink.
INK = 235
# Render scale for the free-space check.
ROOM_SCALE = 2.0

NOT_WORDS = {
    "ms", "ns", "us", "µs", "sec", "min", "hr", "hz", "khz", "mhz", "ghz", "kg", "mg", "km",
    "cm", "mm", "nm", "db", "dpi", "px", "pt", "kb", "mb", "gb", "tb", "fps", "rpm", "log",
    "ln", "exp", "sin", "cos", "tan", "max", "arg", "lr",
}  # fmt: skip
TOKEN = re.compile(r"[\w]+", re.UNICODE)


@dataclass(frozen=True, slots=True)
class Piece:
    """One text object of a page, with its place on the page."""

    text: str
    box: Box
    size: float
    rotation: int
    """Counter-clockwise, rounded to 0, 90, 180 or 270; other angles are `-1`."""
    math: bool
    in_form: bool
    """Inside a form XObject (an included figure), where it cannot be taken off the page."""


@dataclass(frozen=True, slots=True)
class FoundLabel:
    text: str
    box: Box
    size: float
    rotation: int
    align: Literal["left", "center"]
    in_form: bool


def pieces(page: pdfium.PdfPage) -> list[Piece]:
    """Every text object of `page`, forms included, in content order."""
    left, _, _, high = page.get_cropbox() or page.get_mediabox() or (0, 0, 612, 792)
    textpage = page.get_textpage()
    out: list[Piece] = []
    try:
        top_level = [obj.raw for obj in page.get_objects(max_depth=1)]
        _walk(top_level, (1, 0, 0, 1, 0, 0), textpage, left, high, out, 0)
    finally:
        textpage.close()
    return out


Matrix = tuple[float, float, float, float, float, float]
# A PDFium page object handle (`FPDF_PAGEOBJECT`), only passed back to PDFium.
PageObject = object


def _walk(
    objects: list[PageObject],
    outer: Matrix,
    textpage: pdfium.PdfTextPage,
    left: float,
    high: float,
    out: list[Piece],
    depth: int,
) -> None:
    for obj in objects:
        kind = raw.FPDFPageObj_GetType(obj)
        if kind == raw.FPDF_PAGEOBJ_FORM and depth < MAX_FORM_DEPTH:
            inner = _compose(_matrix(obj), outer)
            count = raw.FPDFFormObj_CountObjects(obj)
            children = [raw.FPDFFormObj_GetObject(obj, i) for i in range(count)]
            _walk(children, inner, textpage, left, high, out, depth + 1)
        elif kind == raw.FPDF_PAGEOBJ_TEXT:
            piece = _piece(obj, outer, textpage, left, high, depth > 0)
            if piece is not None:
                out.append(piece)


def _piece(
    obj: PageObject,
    outer: Matrix,
    textpage: pdfium.PdfTextPage,
    left: float,
    high: float,
    in_form: bool,
) -> Piece | None:
    text = _text(obj, textpage)
    if not text.strip():
        return None
    x0, y0, x1, y1 = (ctypes.c_float() for _ in range(4))
    if not raw.FPDFPageObj_GetBounds(obj, x0, y0, x1, y1):
        return None
    # The bounds of an object in a form are in the form's space.
    corners = [
        (x0.value, y0.value),
        (x1.value, y0.value),
        (x0.value, y1.value),
        (x1.value, y1.value),
    ]
    if in_form:
        corners = [_apply(outer, x, y) for x, y in corners]
    xs = [x for x, _ in corners]
    ys = [y for _, y in corners]
    box = Box(min(xs) - left, high - max(ys), max(xs) - left, high - min(ys))
    full = _compose(_matrix(obj), outer) if in_form else _matrix(obj)
    a, b, c, d, _, _ = full
    size = ctypes.c_float()
    raw.FPDFTextObj_GetFontSize(obj, size)
    scale = math.hypot(c, d) or 1.0
    angle = math.degrees(math.atan2(b, a)) % 360
    rounded = round(angle / 90) * 90 % 360
    rotation = rounded if abs(angle - rounded) < 2 or abs(angle - rounded - 360) < 2 else -1
    return Piece(text, box, size.value * scale, rotation, _is_math(obj), in_form)


def _text(obj: PageObject, textpage: pdfium.PdfTextPage) -> str:
    length = raw.FPDFTextObj_GetText(obj, textpage, None, 0)
    if length <= 2:
        return ""
    buffer = ctypes.create_string_buffer(length)
    raw.FPDFTextObj_GetText(
        obj, textpage, ctypes.cast(buffer, ctypes.POINTER(raw.FPDF_WCHAR)), length
    )
    decoded = buffer.raw[: length - 2].decode("utf-16-le", "replace")
    return "".join(_clean(ord(c)) if not c.isspace() else " " for c in decoded)


def _is_math(obj: PageObject) -> bool:
    font = raw.FPDFTextObj_GetFont(obj)
    if not font:
        return False
    name = ctypes.create_string_buffer(256)
    length = raw.FPDFFont_GetBaseFontName(font, name, len(name))
    base = name.raw[: max(0, min(length, len(name)) - 1)].decode("utf-8", "replace")
    return MATH_FONT.search(base.split("+")[-1]) is not None


def _matrix(obj: PageObject) -> Matrix:
    m = raw.FS_MATRIX()
    if not raw.FPDFPageObj_GetMatrix(obj, m):
        return (1, 0, 0, 1, 0, 0)
    return (m.a, m.b, m.c, m.d, m.e, m.f)


def _compose(first: Matrix, then: Matrix) -> Matrix:
    """`first` applied, then `then` (PDF row-vector order)."""
    a1, b1, c1, d1, e1, f1 = first
    a2, b2, c2, d2, e2, f2 = then
    return (
        a1 * a2 + b1 * c2,
        a1 * b2 + b1 * d2,
        c1 * a2 + d1 * c2,
        c1 * b2 + d1 * d2,
        e1 * a2 + f1 * c2 + e2,
        e1 * b2 + f1 * d2 + f2,
    )


def _apply(m: Matrix, x: float, y: float) -> tuple[float, float]:
    a, b, c, d, e, f = m
    return a * x + c * y + e, b * x + d * y + f


def labels(found: list[Piece], region: Box) -> list[FoundLabel]:
    """The labels inside `region`: pieces on one line joined, only words kept, in reading
    order (top to bottom, then left to right)."""
    inside = [p for p in found if region.holds_center_of(p.box) and p.rotation >= 0]
    lines: list[list[Piece]] = []
    for piece in sorted(inside, key=_reading_key):
        last = lines[-1][-1] if lines else None
        if last is not None and _same_line(last, piece):
            lines[-1].append(piece)
        else:
            lines.append([piece])
    out: list[FoundLabel] = []
    for line in lines:
        words = [p for p in line if not p.math]
        text = " ".join(p.text.strip() for p in line)
        text = re.sub(r"\s+", " ", text).strip()
        if not words or not is_words(" ".join(p.text for p in words)):
            continue
        box = line[0].box
        for p in line[1:]:
            box = box.union(p.box)
        size = max(p.size for p in line)
        if size < MIN_SIZE:
            continue
        in_form = any(p.in_form for p in line)
        out.append(FoundLabel(text, box, round(size, 2), line[0].rotation, "center", in_form))
    return _aligned(out)


def _reading_key(p: Piece) -> tuple[int, float, float]:
    if p.rotation in (90, 270):
        return (p.rotation, round(p.box.x0), p.box.bottom if p.rotation == 90 else p.box.top)
    return (p.rotation, round(p.box.bottom), p.box.x0)


def _same_line(a: Piece, b: Piece) -> bool:
    if a.rotation != b.rotation:
        return False
    size = max(a.size, b.size)
    if a.rotation in (0, 180):
        same = abs(a.box.bottom - b.box.bottom) < 0.3 * size
        gap = b.box.x0 - a.box.x1
    else:
        same = abs(a.box.x0 - b.box.x0) < 0.3 * size
        gap = (a.box.top - b.box.bottom) if a.rotation == 90 else (b.box.top - a.box.bottom)
    return same and -0.2 * size <= gap <= JOIN_GAP * size


def _aligned(found: list[FoundLabel]) -> list[FoundLabel]:
    """Labels that start at the same place as another one (legend entries, list-like
    boxes) are left-aligned; the others keep their centre."""
    out = []
    for label in found:
        lined_up = any(
            other is not label
            and other.rotation == label.rotation == 0
            and abs(other.box.x0 - label.box.x0) < 1.0
            for other in found
        )
        out.append(replace(label, align="left" if lined_up else "center"))
    return out


def is_words(text: str) -> bool:
    """True if `text` holds at least one word: two or more letters, not all capitals, no
    capital after the first letter (`ReLU`, `ResNet`), not a unit or function name. The same
    rule as `is_words` in the app's LaTeX importer."""
    for token in TOKEN.findall(text):
        if (
            len(token) >= 2
            and token.isalpha()
            and not token.isupper()
            and not any(c.isupper() for c in token[1:])
            and token.lower() not in NOT_WORDS
        ):
            return True
    return False


def free_room(
    scratch: pdfium.PdfDocument, number: int, region: Box, found: list[FoundLabel]
) -> list[tuple[float, float]]:
    """For each label, the free room (points) before and after it along its line, within
    `region`, without ink (the figure rendered without text) or another label.

    `scratch` is a copy of the document only for this: its page `number` (from 1) loses its
    text in memory and is not saved."""
    page = scratch[number - 1]
    try:
        width = page.get_width()
        height = page.get_height()
        removed = _hide_text(page)
        crop = (region.x0, height - region.bottom, width - region.x1, region.top)
        bitmap = page.render(scale=ROOM_SCALE, crop=crop)  # pyright: ignore[reportArgumentType]
        image = bitmap.to_pil()
        for obj in removed:
            raw.FPDFPageObj_Destroy(obj)
    finally:
        page.close()
    return rooms_in(image, region, ROOM_SCALE, found)


def rooms_in(
    image: Image.Image, region: Box, scale: float, found: list[FoundLabel]
) -> list[tuple[float, float]]:
    """As `free_room`, measured on `image`: `region` without its labels' text, drawn at
    `scale` pixels per unit of the labels' boxes."""
    gray = image.convert("L")
    pixels = gray.load()
    if pixels is None:
        return [(0.0, 0.0) for _ in found]
    w, h = gray.size

    def ink(x: float, y0: float, y1: float) -> bool:
        """Any ink in the column at x between y0 and y1 (units of the boxes)."""
        px = int((x - region.x0) * scale)
        if px < 0 or px >= w:
            return True
        for py in range(int((y0 - region.top) * scale), int((y1 - region.top) * scale)):
            if 0 <= py < h and pixels[px, py] < INK:  # type: ignore[operator]
                return True
        return False

    def ink_row(y: float, x0: float, x1: float) -> bool:
        py = int((y - region.top) * scale)
        if py < 0 or py >= h:
            return True
        for px in range(int((x0 - region.x0) * scale), int((x1 - region.x0) * scale)):
            if 0 <= px < w and pixels[px, py] < INK:  # type: ignore[operator]
                return True
        return False

    out = []
    step = 1.0 / scale
    for label in found:
        others = [o.box for o in found if o is not label]
        b = label.box
        if label.rotation in (0, 180):

            def blocked_x(x: float, b: Box = b, others: list[Box] = others) -> bool:
                return ink(x, b.top, b.bottom) or any(
                    o.x0 <= x <= o.x1 and o.top < b.bottom and b.top < o.bottom for o in others
                )

            before = _run(b.x0, -step, region.x0, blocked_x)
            after = _run(b.x1, step, region.x1, blocked_x)
        else:

            def blocked_y(y: float, b: Box = b, others: list[Box] = others) -> bool:
                return ink_row(y, b.x0, b.x1) or any(
                    o.top <= y <= o.bottom and o.x0 < b.x1 and b.x0 < o.x1 for o in others
                )

            # Along the line: upwards for text read bottom to top (90).
            down = _run(b.bottom, step, region.bottom, blocked_y)
            up = _run(b.top, -step, region.top, blocked_y)
            before, after = (down, up) if label.rotation == 90 else (up, down)
        # Keep a small gap from whatever stops the run.
        gap = 0.3 * label.size
        out.append((round(max(before - gap, 0), 2), round(max(after - gap, 0), 2)))
    return out


def _run(start: float, step: float, limit: float, blocked: object) -> float:
    """How far from `start`, in steps of `step`, until `blocked` or `limit`."""
    assert callable(blocked)
    pos = start + step
    while (pos <= limit) if step > 0 else (pos >= limit):
        if blocked(pos):
            break
        pos += step
    return max(abs(pos - start) - abs(step), 0)


def _hide_text(page: pdfium.PdfPage) -> list[PageObject]:
    """Takes every text object off the page in memory, forms included; returns them, now
    owned by the caller."""
    removed: list[PageObject] = []

    def walk(objects: list[PageObject], form: PageObject | None, depth: int) -> None:
        for obj in objects:
            kind = raw.FPDFPageObj_GetType(obj)
            if kind == raw.FPDF_PAGEOBJ_FORM and depth < MAX_FORM_DEPTH:
                count = raw.FPDFFormObj_CountObjects(obj)
                walk([raw.FPDFFormObj_GetObject(obj, i) for i in range(count)], obj, depth + 1)
            elif kind == raw.FPDF_PAGEOBJ_TEXT:
                ok = (
                    raw.FPDFFormObj_RemoveObject(form, obj)
                    if form is not None
                    else raw.FPDFPage_RemoveObject(page.raw, obj)
                )
                if ok:
                    removed.append(obj)

    walk([obj.raw for obj in page.get_objects(max_depth=1)], None, 0)
    return removed


@dataclass(frozen=True, slots=True)
class FigureFile:
    """The labels of a figure kept in a PDF file of its own (an included figure of a LaTeX
    paper), in the coordinates of its first page."""

    width: float
    height: float
    labels: list[FoundLabel]
    rooms: list[tuple[float, float]]
    """The free room before and after each label, as `free_room` gives it."""


def read_figure(path: Path) -> FigureFile:
    """The labels of the first page of the figure PDF at `path`.

    Raises `pdfium.PdfiumError` if it is not a readable PDF."""
    data = path.read_bytes()
    pdf = pdfium.PdfDocument(data)
    try:
        page = pdf[0]
        try:
            width = page.get_width()
            height = page.get_height()
            region = Box(0, 0, width, height)
            found = labels(pieces(page), region)
        finally:
            page.close()
    finally:
        pdf.close()
    if not found:
        return FigureFile(round(width, 2), round(height, 2), [], [])
    # A second copy: the free-room check takes the text off its page in memory.
    scratch = pdfium.PdfDocument(data)
    try:
        rooms = free_room(scratch, 1, region, found)
    finally:
        scratch.close()
    return FigureFile(round(width, 2), round(height, 2), found, rooms)
