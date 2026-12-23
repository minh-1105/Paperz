"""Where the parts of a text object are.

LaTeX often draws a whole row of a table with one operator, moving on between the cells. PDFium
makes one object of it. To take one cell off the page, or to know that this can be done, the
object is cut at its wide gaps.
"""

import ctypes
import math
from dataclasses import dataclass
from typing import Any

import pypdfium2 as pdfium
import pypdfium2.raw as raw

from .chars import Box
from .figures import bounds_of, text_objects

# A gap this wide, in font sizes, separates cells (as in `layout.split_cells`).
WIDE = 0.7


@dataclass(frozen=True, slots=True)
class Glyph:
    """A character that shows, in PDF page coordinates."""

    x: float
    y: float
    """Its origin."""
    x0: float
    x1: float


def address(obj: Any) -> int:
    return ctypes.cast(obj, ctypes.c_void_p).value or 0


def glyphs_of(page: pdfium.PdfPage) -> dict[int, list[Glyph]]:
    """The characters of each text object of `page`, by the object's address."""
    found: dict[int, list[Glyph]] = {}
    textpage = page.get_textpage()
    x0, x1, y0, y1, x, y = (ctypes.c_double() for _ in range(6))
    try:
        for i in range(textpage.count_chars()):
            if raw.FPDFText_IsGenerated(textpage, i) == 1:
                continue
            raw.FPDFText_GetCharBox(textpage, i, x0, x1, y0, y1)
            if x1.value - x0.value <= 0:
                continue
            raw.FPDFText_GetCharOrigin(textpage, i, x, y)
            glyph = Glyph(x.value, y.value, x0.value, x1.value)
            glyphs = found.setdefault(address(raw.FPDFText_GetTextObject(textpage, i)), [])
            # A ligature reads as several characters in one place.
            if not glyphs or glyphs[-1] != glyph:
                glyphs.append(glyph)
    finally:
        textpage.close()
    return found


def cut(glyphs: list[Glyph], count: int) -> list[list[Glyph]] | None:
    """`glyphs` cut at the `count` widest gaps; `None` if there are not as many."""
    if len(glyphs) <= count:
        return None
    gaps = [b.x0 - a.x1 for a, b in zip(glyphs, glyphs[1:], strict=False)]
    widest = sorted(sorted(range(len(gaps)), key=lambda i: -gaps[i])[:count])
    edges = [0, *(i + 1 for i in widest), len(glyphs)]
    return [glyphs[a:b] for a, b in zip(edges, edges[1:], strict=False)]


def text_runs(page: pdfium.PdfPage) -> list[Box]:
    """The boxes of the text objects of `page`, cut at wide gaps, with the origin at the top
    left of the visible page. An object in a form stays whole: it cannot be cut."""
    left, _, _, high = page.get_cropbox() or page.get_mediabox() or (0, 0, 612, 792)
    glyphs = glyphs_of(page)
    out: list[Box] = []
    for obj, outer, hidden in text_objects(page):
        bounds = bounds_of(obj, outer)
        if hidden or bounds is None:
            continue
        top, bottom = high - bounds.bottom, high - bounds.top
        own = glyphs.get(address(obj), [])
        wide = 0
        if outer is None and own:
            size = _size(obj)
            wide = sum(b.x0 - a.x1 > WIDE * size for a, b in zip(own, own[1:], strict=False))
        parts = cut(own, wide) if wide else None
        if parts is None:
            out.append(Box(bounds.x0 - left, top, bounds.x1 - left, bottom))
            continue
        out += [Box(part[0].x0 - left, top, part[-1].x1 - left, bottom) for part in parts]
    return out


def _size(obj: Any) -> float:
    size, m = ctypes.c_float(), raw.FS_MATRIX()
    raw.FPDFTextObj_GetFontSize(obj, size)
    raw.FPDFPageObj_GetMatrix(obj, m)
    return size.value * (math.hypot(m.a, m.b) or 1)
