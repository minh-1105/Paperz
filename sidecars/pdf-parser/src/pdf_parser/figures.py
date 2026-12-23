"""The words drawn inside a figure: axis titles, legend entries, the boxes of a diagram.

They are read from the text objects of the page, including those inside form XObjects (an
included figure keeps its text there), with the position, size and rotation each has on the
page. Pieces on one line are joined, and only labels that are words are kept: numbers, ticks,
math, units, code and web addresses stay in the figure as they are. `wrapped` then joins the
lines of a label written on several.

`with_room` says how far each label may grow along its line without touching ink or another
label: the figure is rendered without its text (PDFium renders the objects in memory, so the
text is only taken off the copy in memory) and the free run beside each label is measured.

Coordinates are in points with the origin at the top left of the visible page, as in
`chars.py`.
"""

import ctypes
import math
import re
from collections.abc import Iterator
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
# A gap wider than this between two of them is a space (some programs draw letter by letter).
SPACE_GAP = 0.22
# Lines of one label are at most this many font sizes apart, baseline to baseline.
LINE_STEP = 1.45
# A left-aligned line this long (in font sizes) may go on in the next one.
LONG_LINE = 8.0
# How far left of a legend entry its mark is looked for, in font sizes.
MARK_REACH = 2.5
# Labels with a translation shorter than this are not worth placing (points).
MIN_SIZE = 3.0
# A pixel whose brightness (0–255) is this far from the background's is ink.
INK = 20
# Render scale for the free-space check.
ROOM_SCALE = 2.0
# How much of a label's height at its top and bottom is not looked beside, in font sizes.
ROOM_EDGE = 0.15

NOT_WORDS = {
    "ms", "ns", "us", "µs", "sec", "min", "hr", "hz", "khz", "mhz", "ghz", "kg", "mg", "km",
    "cm", "mm", "nm", "db", "dpi", "px", "pt", "kb", "mb", "gb", "tb", "fps", "rpm", "log",
    "ln", "exp", "sin", "cos", "tan", "max", "arg", "lr", "conv", "fc",
}  # fmt: skip
TOKEN = re.compile(r"[\w]+", re.UNICODE)
# What only code and web addresses hold: a tag, `name=`, a call, `://`, a dot inside a name.
CODE = re.compile(r"</?\w|=|\w\(\)|://|\w\.[^\W\d_]{2}", re.UNICODE)


@dataclass(frozen=True, slots=True)
class Piece:
    """One text object of a page, with its place on the page."""

    text: str
    box: Box
    size: float
    rotation: int
    """Counter-clockwise, rounded to 0, 90, 180 or 270; other angles are `-1`."""
    math: bool
    base: float
    """Where the baseline is across the line: its y, or its x for turned text."""


@dataclass(frozen=True, slots=True)
class FoundLabel:
    text: str
    box: Box
    size: float
    rotation: int
    align: Literal["left", "center"]
    base: float
    """As `Piece.base`; of the last line."""
    lines: int = 1


def pieces(page: pdfium.PdfPage) -> list[Piece]:
    """Every text object of `page` that shows, forms included, in content order."""
    left, _, _, high = page.get_cropbox() or page.get_mediabox() or (0, 0, 612, 792)
    textpage = page.get_textpage()
    try:
        found = [
            _piece(obj, outer, textpage, left, high)
            for obj, outer, hidden in text_objects(page)
            if not hidden
        ]
        return [piece for piece in found if piece is not None]
    finally:
        textpage.close()


Matrix = tuple[float, float, float, float, float, float]
# A PDFium page object handle (`FPDF_PAGEOBJECT`), only passed back to PDFium.
PageObject = object


def text_objects(page: pdfium.PdfPage) -> Iterator[tuple[PageObject, Matrix | None, bool]]:
    """Every text object of `page` in content order: the object, the place of the form it is
    in (`None` on the page itself), and whether it is clipped away: a plot cropped on its
    page still has the text of what was cropped."""

    def walk(
        objects: list[PageObject], outer: Matrix | None, clip: Box | None, depth: int
    ) -> Iterator[tuple[PageObject, Matrix | None, bool]]:
        for obj in objects:
            kind = raw.FPDFPageObj_GetType(obj)
            if kind == raw.FPDF_PAGEOBJ_FORM and depth < MAX_FORM_DEPTH:
                inner = matrix_of(obj) if outer is None else compose(matrix_of(obj), outer)
                yield from walk(form_objects(obj), inner, _clipped(obj, outer, clip), depth + 1)
            elif kind == raw.FPDF_PAGEOBJ_TEXT:
                area = _clipped(obj, outer, clip)
                bounds = bounds_of(obj, outer)
                hidden = (
                    area is not None and bounds is not None and not area.holds_center_of(bounds)
                )
                yield obj, outer, hidden

    yield from walk([obj.raw for obj in page.get_objects(max_depth=1)], None, None, 0)


def visible_bounds(page: pdfium.PdfPage) -> Iterator[list[Box]]:
    """What each drawing or image of `page` shows, in PDF page coordinates (`top` is the
    lower edge): one box, or for a form one for each object in it (words included)."""

    def shown_of(obj: PageObject, outer: Matrix | None, clip: Box | None) -> Box | None:
        bounds = bounds_of(obj, outer)
        area = _clipped(obj, outer, clip)
        if bounds is None or area is None:
            return bounds
        box = Box(
            max(bounds.x0, area.x0),
            max(bounds.top, area.top),
            min(bounds.x1, area.x1),
            min(bounds.bottom, area.bottom),
        )
        return box if box.width >= 0 and box.height >= 0 else None

    def walk(form: PageObject, outer: Matrix | None, clip: Box | None, depth: int) -> list[Box]:
        inner = matrix_of(form) if outer is None else compose(matrix_of(form), outer)
        area = _clipped(form, outer, clip)
        found: list[Box] = []
        for obj in form_objects(form):
            if raw.FPDFPageObj_GetType(obj) == raw.FPDF_PAGEOBJ_FORM and depth < MAX_FORM_DEPTH:
                found += walk(obj, inner, area, depth + 1)
            elif (box := shown_of(obj, inner, area)) is not None:
                found.append(box)
        return found

    for obj in page.get_objects(max_depth=1):
        kind = raw.FPDFPageObj_GetType(obj.raw)
        if kind == raw.FPDF_PAGEOBJ_TEXT:
            continue
        if kind == raw.FPDF_PAGEOBJ_FORM:
            boxes = walk(obj.raw, None, None, 1)
        else:
            box = shown_of(obj.raw, None, None)
            boxes = [] if box is None else [box]
        if boxes:
            yield boxes


def form_objects(form: PageObject) -> list[PageObject]:
    """The objects of a form object."""
    return [raw.FPDFFormObj_GetObject(form, i) for i in range(raw.FPDFFormObj_CountObjects(form))]


def _clipped(obj: PageObject, outer: Matrix | None, clip: Box | None) -> Box | None:
    """`clip` narrowed to the bounds of the clip paths of `obj`, in PDF page coordinates
    (`top` is the lower edge); `None` for no limit."""
    path = raw.FPDFPageObj_GetClipPath(obj)
    if not path:
        return clip
    x, y = ctypes.c_float(), ctypes.c_float()
    for i in range(max(raw.FPDFClipPath_CountPaths(path), 0)):
        points = []
        for k in range(max(raw.FPDFClipPath_CountPathSegments(path, i), 0)):
            segment = raw.FPDFClipPath_GetPathSegment(path, i, k)
            if raw.FPDFPathSegment_GetPoint(segment, x, y):
                points.append((x.value, y.value))
        if not points:
            continue
        area = _around(points, outer)
        clip = (
            area
            if clip is None
            else Box(
                max(clip.x0, area.x0),
                max(clip.top, area.top),
                min(clip.x1, area.x1),
                min(clip.bottom, area.bottom),
            )
        )
    return clip


def _around(points: list[tuple[float, float]], outer: Matrix | None) -> Box:
    if outer is not None:
        points = [apply(outer, x, y) for x, y in points]
    xs = [x for x, _ in points]
    ys = [y for _, y in points]
    return Box(min(xs), min(ys), max(xs), max(ys))


def bounds_of(obj: PageObject, outer: Matrix | None) -> Box | None:
    """The bounds of `obj`, in a form placed by `outer`, in PDF page coordinates (`top` is
    the lower edge)."""
    x0, y0, x1, y1 = (ctypes.c_float() for _ in range(4))
    if not raw.FPDFPageObj_GetBounds(obj, x0, y0, x1, y1):
        return None
    # The bounds of an object in a form are in the form's space.
    corners = [(x.value, y.value) for x in (x0, x1) for y in (y0, y1)]
    return _around(corners, outer)


def _piece(
    obj: PageObject, outer: Matrix | None, textpage: pdfium.PdfTextPage, left: float, high: float
) -> Piece | None:
    text = _text(obj, textpage)
    if not text.strip():
        return None
    bounds = bounds_of(obj, outer)
    if bounds is None:
        return None
    box = Box(bounds.x0 - left, high - bounds.bottom, bounds.x1 - left, high - bounds.top)
    full = matrix_of(obj) if outer is None else compose(matrix_of(obj), outer)
    a, b, c, d, e, f = full
    size = ctypes.c_float()
    raw.FPDFTextObj_GetFontSize(obj, size)
    scale = math.hypot(c, d) or 1.0
    angle = math.degrees(math.atan2(b, a)) % 360
    rounded = round(angle / 90) * 90 % 360
    rotation = rounded if abs(angle - rounded) < 2 or abs(angle - rounded - 360) < 2 else -1
    base = e - left if rotation in (90, 270) else high - f
    return Piece(text, box, size.value * scale, rotation, _is_math(obj), base)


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


def matrix_of(obj: PageObject) -> Matrix:
    m = raw.FS_MATRIX()
    if not raw.FPDFPageObj_GetMatrix(obj, m):
        return (1, 0, 0, 1, 0, 0)
    return (m.a, m.b, m.c, m.d, m.e, m.f)


def compose(first: Matrix, then: Matrix) -> Matrix:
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


def apply(m: Matrix, x: float, y: float) -> tuple[float, float]:
    a, b, c, d, e, f = m
    return a * x + c * y + e, b * x + d * y + f


def labels(found: list[Piece], region: Box, *, whole: bool = False) -> list[FoundLabel]:
    """The labels inside `region`, one for each line: pieces on one line joined, only words
    kept, in reading order (top to bottom, then left to right). With `whole`, each piece is a line
    already."""
    out: list[FoundLabel] = []
    for line in _lines(
        [p for p in found if region.holds_center_of(p.box) and p.rotation >= 0], whole
    ):
        words = [p for p in line if not p.math]
        if not words or not is_words(_joined(words, scripts=False)):
            continue
        box = line[0].box
        for p in line[1:]:
            box = box.union(p.box)
        size = max(p.size for p in line)
        if size < MIN_SIZE:
            continue
        out.append(
            FoundLabel(
                text=_joined(line),
                box=box,
                size=round(size, 2),
                rotation=line[0].rotation,
                align="center",
                base=line[0].base,
            )
        )
    return _aligned(out)


def _lines(found: list[Piece], whole: bool) -> list[list[Piece]]:
    """`found` as lines: pieces on one baseline, close to each other (never joined when
    each is `whole`)."""
    rows: list[list[Piece]] = []
    for piece in sorted(found, key=lambda p: (p.rotation, p.base)):
        first = rows[-1][0] if rows else None
        if (
            first is not None
            and first.rotation == piece.rotation
            and abs(first.base - piece.base) < 0.25 * max(first.size, piece.size)
        ):
            rows[-1].append(piece)
        else:
            rows.append([piece])
    lines: list[list[Piece]] = []
    for row in rows:
        row.sort(key=lambda p: _span(p)[0])
        line = [row[0]]
        for piece in row[1:]:
            if not whole and _joins(line[-1], piece):
                line.append(piece)
            else:
                lines.append(line)
                line = [piece]
        lines.append(line)
    return lines


def _joins(a: Piece, b: Piece) -> bool:
    size = max(a.size, b.size)
    # A large quotation mark beside a text is a drawing.
    if min(a.size, b.size) < 0.8 * size and (_is_quote(a.text) or _is_quote(b.text)):
        return False
    return -0.2 * size <= _gap(a, b) <= JOIN_GAP * size


def _is_quote(text: str) -> bool:
    return not text.strip(" \"'“”‘’")


def _span(p: Piece) -> tuple[float, float]:
    """Where `p` starts and ends along its line, growing in reading direction."""
    match p.rotation:
        case 90:
            return -p.box.bottom, -p.box.top
        case 180:
            return -p.box.x1, -p.box.x0
        case 270:
            return p.box.top, p.box.bottom
        case _:
            return p.box.x0, p.box.x1


def _gap(a: Piece, b: Piece) -> float:
    return _span(b)[0] - _span(a)[1]


def _joined(line: list[Piece], *, scripts: bool = True) -> str:
    """The text of `line`. Without `scripts`, an index is set apart (`W q`): with its letter
    it would look like a word."""
    text = line[0].text
    for a, b in zip(line, line[1:], strict=False):
        index = min(a.size, b.size) < 0.85 * max(a.size, b.size)
        if _gap(a, b) > SPACE_GAP * max(a.size, b.size) or (index and not scripts):
            text += " "
        text += b.text
    return re.sub(r"\s+", " ", text).strip()


def wrapped(
    found: list[FoundLabel], image: Image.Image, region: Box, scale: float
) -> list[FoundLabel]:
    """`found` with the lines of each label written on several joined into one.

    `image` is `region` without its labels' text, at `scale` pixels per unit of the boxes:
    lines with a border drawn between them are labels of their own."""
    view = _View(image, region, scale)
    out: list[FoundLabel] = []
    for label in found:
        for i, above in enumerate(out):
            if (
                _goes_on(above, label)
                and not view.line_between(above.box, label.box)
                and not view.marked(above, label)
            ):
                out[i] = replace(
                    above,
                    text=_continued(above.text, label.text),
                    box=above.box.union(label.box),
                    size=max(above.size, label.size),
                    base=label.base,
                    lines=above.lines + 1,
                )
                break
        else:
            out.append(label)
    return _aligned(out)


def _continued(above: str, below: str) -> str:
    if re.search(r"[^\W\d_]{2}-$", above) and below[0].islower():
        return above[:-1] + below  # A word cut at the end of its line.
    return f"{above} {below}"


def _goes_on(above: FoundLabel, below: FoundLabel) -> bool:
    """Whether `below` looks like the next line of `above`."""
    size = max(above.size, below.size)
    step = below.base - above.base
    if (
        above.rotation != 0
        or below.rotation != 0
        or min(above.size, below.size) < 0.8 * size
        or not 0.8 * size < step <= LINE_STEP * size
        or above.text == below.text
    ):
        return False
    a, b = above.box, below.box
    centered = abs(a.x0 + a.x1 - b.x0 - b.x1) < 0.6 * size
    left = _start_together(above, below)
    return centered or left and a.width > LONG_LINE * size and below.text[0].islower()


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
    capital after the first letter (`ReLU`, `ResNet`), not a unit or function name, not part
    of something with a digit (`gpt-3.5-turbo`) or of code. The same rule as `is_words` in
    the app's LaTeX importer."""
    for chunk in text.split():
        if any(c.isnumeric() for c in chunk) or CODE.search(chunk):
            continue
        for token in TOKEN.findall(chunk):
            if (
                len(token) >= 2
                and token.isalpha()
                and not token.isupper()
                and not any(c.isupper() for c in token[1:])
                and token.lower() not in NOT_WORDS
            ):
                return True
    return False


def with_room(
    scratch: pdfium.PdfDocument, number: int, region: Box, found: list[FoundLabel]
) -> tuple[list[FoundLabel], list[tuple[float, float]]]:
    """The labels `found` on page `number` (from 1), those on several lines joined
    (`wrapped`), and for each the free room (points) before and after it along its line,
    within `region`, without ink (the figure rendered without text) or another label.

    `scratch` is a copy of the document only for this: the page loses its text in memory and
    is not saved."""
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
    joined = wrapped(found, image, region, ROOM_SCALE)
    return joined, rooms_in(image, region, ROOM_SCALE, joined)


def _start_together(a: FoundLabel, b: FoundLabel) -> bool:
    return abs(a.box.x0 - b.box.x0) < 0.3 * max(a.size, b.size)


class _View:
    """`region` drawn at `scale` pixels per unit, without its labels' text."""

    def __init__(self, image: Image.Image, region: Box, scale: float) -> None:
        self.gray = image.convert("L")
        self.region = region
        self.scale = scale
        self.width, self.height = self.gray.size

    def _x(self, x: float) -> int:
        return int((x - self.region.x0) * self.scale)

    def _y(self, y: float) -> int:
        return int((y - self.region.top) * self.scale)

    def _crop(self, x0: float, y0: float, x1: float, y1: float) -> Image.Image | None:
        left, top = max(self._x(x0), 0), max(self._y(y0), 0)
        right, bottom = min(self._x(x1), self.width), min(self._y(y1), self.height)
        if left >= right or top >= bottom:
            return None
        return self.gray.crop((left, top, right, bottom))

    def background(self, box: Box) -> int:
        """The brightness behind the label at `box`: what most of it is (white, the fill of
        the box it stands in)."""
        crop = self._crop(box.x0, box.top, box.x1, box.bottom)
        if crop is None:
            return 255
        counts = crop.histogram()
        return max(range(256), key=counts.__getitem__)

    def ink(self, x0: float, y0: float, x1: float, y1: float, background: int) -> float:
        """The share of the area that is not `background`."""
        crop = self._crop(x0, y0, x1, y1)
        if crop is None:
            return 0.0
        counts = crop.histogram()
        near = sum(counts[max(background - INK, 0) : background + INK + 1])
        return 1 - near / sum(counts)

    def line_between(self, above: Box, below: Box) -> bool:
        """Whether something is drawn all along between two lines of text."""
        x0, x1 = max(above.x0, below.x0), min(above.x1, below.x1)
        background = self.background(above)
        # From inside the lines, whose own text is not on the picture.
        y = (above.top + above.bottom) / 2
        end = (below.top + below.bottom) / 2
        step = 1 / self.scale
        while y < end:
            if self.ink(x0, y, x1, y + step, background) > 0.8:
                return True
            y += step
        return False

    def marked(self, above: FoundLabel, below: FoundLabel) -> bool:
        """Whether each of two lines has a mark on its left, one below the other, as the
        entries of a legend do. What is also drawn between the two (a border) is no mark,
        nor is what is on both sides (the drawing the label stands on)."""
        reach = MARK_REACH * above.size
        left = min(above.box.x0, below.box.x0)
        right = max(above.box.x1, below.box.x1)
        return self._mark_in(left - reach, left, above, below) and not self._mark_in(
            right, right + reach, above, below
        )

    def _mark_in(self, x0: float, x1: float, above: FoundLabel, below: FoundLabel) -> bool:
        size = above.size
        background = self.background(above.box)
        step = 1 / self.scale

        def drawn(x: float, y0: float, y1: float) -> bool:
            return self.ink(x, y0, x + step, y1, background) > 0

        x = x0
        while x < x1 - step:
            if (
                drawn(x, above.base - 0.6 * size, above.base)
                and drawn(x, below.base - 0.6 * size, below.base)
                and not drawn(x, above.base + 0.1 * size, below.base - 0.8 * size)
            ):
                return True
            x += step
        return False


def rooms_in(
    image: Image.Image, region: Box, scale: float, found: list[FoundLabel]
) -> list[tuple[float, float]]:
    """The free room of each label as `with_room` gives it, measured on `image`: `region`
    without its labels' text, drawn at `scale` pixels per unit of the labels' boxes."""
    view = _View(image, region, scale)
    out = []
    step = 1.0 / scale
    for label in found:
        others = [o.box for o in found if o is not label]
        b = label.box
        behind = view.background(b)
        # Not the whole height: a box read by OCR may reach a border above or below.
        edge = min(ROOM_EDGE * label.size, 0.3 * min(b.width, b.height))
        if label.rotation in (0, 180):

            def blocked_x(
                x: float,
                b: Box = b,
                others: list[Box] = others,
                behind: int = behind,
                edge: float = edge,
            ) -> bool:
                return view.ink(x, b.top + edge, x + step, b.bottom - edge, behind) > 0 or any(
                    o.x0 <= x <= o.x1 and o.top < b.bottom and b.top < o.bottom for o in others
                )

            before = _run(b.x0, -step, region.x0, blocked_x)
            after = _run(b.x1, step, region.x1, blocked_x)
        else:

            def blocked_y(
                y: float,
                b: Box = b,
                others: list[Box] = others,
                behind: int = behind,
                edge: float = edge,
            ) -> bool:
                return view.ink(b.x0 + edge, y, b.x1 - edge, y + step, behind) > 0 or any(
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
                walk(form_objects(obj), obj, depth + 1)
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
    """The free room before and after each label, as `with_room` gives it."""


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
        found, rooms = with_room(scratch, 1, region, found)
    finally:
        scratch.close()
    return FigureFile(round(width, 2), round(height, 2), found, rooms)
