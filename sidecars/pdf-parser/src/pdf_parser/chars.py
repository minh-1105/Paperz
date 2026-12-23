"""Reading characters and drawings from a PDF page with PDFium.

Coordinates are in points with the origin at the top left of the visible page.
"""

import ctypes
import math
import re
from dataclasses import dataclass
from typing import Any

import pypdfium2 as pdfium
import pypdfium2.raw as raw

from .symbols import EXTENSIBLE_FONT, draws_bar, hangs, symbol

# Fonts that hold only mathematics. CMR (roman) is left out: it is also a text font.
MATH_FONT = re.compile(
    r"^(CMMI|CMSY|CMEX|CMBSY|CMMIB|LMMath|LMMI|LMSY|LMEX|MSAM|MSBM|EUFM|EUSM|EURM|LASY|RSFS|WASY"
    r"|STMARY|BBM|DSROM|TXSY|TXMI|TXEX|PXSY|PXMI|PXEX|NEWTXMI|NTXMI|NTXSY|RMTMI|MTMI|MTSY|MTEX"
    r"|MT2MI|MT2SY|Symbol|FdSymbol|AdvP4C4E)|Math",
    re.IGNORECASE,
)
MONO_FONT = re.compile(r"CMTT|SFTT|LMMono|Mono|Courier|Typewriter|NimbusMonL|Consol|txtt", re.I)
ITALIC_FONT = re.compile(r"Ital|Obli|CMTI|SFTI|-It$|\.I$|CMBXTI", re.I)
BOLD_FONT = re.compile(r"Bold|-Medi|CMBX|SFBX|LMRoman\d+-Bold|Heavy|Black|Semibold|\.B$", re.I)

# PDFium's text for a hyphen at the end of a line.
LINE_HYPHENS = {0x02, 0xFFFE}
LIGATURES = {
    "⁄": "/",
    "ﬀ": "ff",
    "ﬁ": "fi",
    "ﬂ": "fl",
    "ﬃ": "ffi",
    "ﬄ": "ffl",
    "ﬅ": "ft",
    "ﬆ": "st",
}
BAD = "�"


@dataclass(frozen=True, slots=True)
class Box:
    x0: float
    top: float
    x1: float
    bottom: float

    @property
    def width(self) -> float:
        return self.x1 - self.x0

    @property
    def height(self) -> float:
        return self.bottom - self.top

    def union(self, other: "Box") -> "Box":
        return Box(
            min(self.x0, other.x0),
            min(self.top, other.top),
            max(self.x1, other.x1),
            max(self.bottom, other.bottom),
        )

    def holds_center_of(self, other: "Box") -> bool:
        x = (other.x0 + other.x1) / 2
        y = (other.top + other.bottom) / 2
        return self.x0 <= x <= self.x1 and self.top <= y <= self.bottom


@dataclass(frozen=True, slots=True)
class Char:
    text: str
    x0: float
    x1: float
    base: float
    """The baseline."""
    size: float
    font: str
    color: int = 0
    """`0xRRGGBB`."""
    top: float = 0
    """The glyph's own bounds."""
    bottom: float = 0
    tex: str = ""
    """Set for a fraction or a root (`formulas.py`), which is one character here."""

    @property
    def math(self) -> bool:
        return bool(self.tex) or MATH_FONT.search(self.font) is not None

    @property
    def bold(self) -> bool:
        return BOLD_FONT.search(self.font) is not None

    @property
    def italic(self) -> bool:
        return ITALIC_FONT.search(self.font) is not None

    @property
    def mono(self) -> bool:
        return MONO_FONT.search(self.font) is not None


SPACE = Char(" ", 0, 0, 0, 0, "")


@dataclass(slots=True)
class Page:
    number: int
    """Counted from 1."""
    width: float
    height: float
    chars: list[Char]
    """In content order, with `SPACE` between words where PDFium sees one."""
    rules: list[Box]
    """Thin horizontal lines."""
    graphics: list[Box]
    """Images and drawings, as far as they show: what is clipped away does not count."""


def _clean(code: int) -> str:
    if code in LINE_HYPHENS:
        return "-"
    if code == 0x88:  # LaTeX's \textbullet, in a font without a Unicode table.
        return "•"
    if (
        code < 32
        or 0x7F <= code < 0xA0
        or 0xE000 <= code < 0xF900
        or code >= 0xFFFD
        or 0xD800 <= code < 0xE000
    ):
        return BAD
    text = chr(code)
    # These brackets mark placeholders; the paper must not be able to write one.
    return {"⟦": "[", "⟧": "]"}.get(text) or LIGATURES.get(text, text)


def read_page(page: pdfium.PdfPage, number: int) -> Page:
    # Falls back to the media box, and that to ANSI A.
    left, low, right, high = page.get_cropbox() or page.get_mediabox() or (0, 0, 612, 792)
    result = Page(number, right - left, high - low, [], [], [])
    _read_chars(page, left, high, result, _hidden(page))
    _read_objects(page, left, high, result)
    return result


def _hidden(page: pdfium.PdfPage) -> set[int]:
    """The addresses of the text objects that are clipped away."""
    from .figures import text_objects  # `figures` builds on this module.

    return {_address(obj) for obj, _, hidden in text_objects(page) if hidden}


def _address(obj: Any) -> int:
    return ctypes.cast(obj, ctypes.c_void_p).value or 0


def _read_chars(
    page: pdfium.PdfPage, left: float, high: float, result: Page, hidden: set[int]
) -> None:
    textpage = page.get_textpage()
    fonts = ctypes.create_string_buffer(256)
    flags = ctypes.c_int()
    x0, x1, y0, y1, x, y = (ctypes.c_double() for _ in range(6))
    matrix = raw.FS_MATRIX()
    red, green, blue, alpha = (ctypes.c_uint() for _ in range(4))
    chars = result.chars
    for i in range(textpage.count_chars()):
        code = raw.FPDFText_GetUnicode(textpage, i)
        if code in (9, 10, 13, 32, 0xA0) and not _is_glyph(textpage, i):
            if chars and chars[-1] is not SPACE:
                chars.append(SPACE)
            continue
        if hidden and _address(raw.FPDFText_GetTextObject(textpage, i)) in hidden:
            continue
        raw.FPDFText_GetMatrix(textpage, i, matrix)
        # Rotated text: axis labels, the arXiv stamp.
        if abs(matrix.b) > 0.1 * abs(matrix.a):
            continue
        raw.FPDFText_GetCharBox(textpage, i, x0, x1, y0, y1)
        raw.FPDFText_GetCharOrigin(textpage, i, x, y)
        size = raw.FPDFText_GetFontSize(textpage, i) * math.hypot(matrix.c, matrix.d)
        length = raw.FPDFText_GetFontInfo(textpage, i, fonts, len(fonts), flags)
        font = fonts.raw[: max(0, min(length, len(fonts)) - 1)].decode("utf-8", "replace")
        color = 0
        if raw.FPDFText_GetFillColor(textpage, i, red, green, blue, alpha):
            color = red.value << 16 | green.value << 8 | blue.value
        name = font.split("+")[-1]
        base = high - y.value
        top, bottom = high - y1.value, high - y0.value
        if draws_bar(code, name):
            _add_bar(result.rules, Box(x0.value - left, top, x1.value - left, bottom))
            continue
        letters = symbol(code, name) or _clean(code)
        if hangs(letters, name):
            # Centred on the line's axis, as TeX sets it.
            base = (top + bottom) / 2 + 0.25 * size
        for letter in letters:
            chars.append(
                Char(
                    letter,
                    x0.value - left,
                    x1.value - left,
                    base,
                    size,
                    name,
                    color,
                    top,
                    bottom,
                )
            )
    textpage.close()


def _add_bar(rules: list[Box], piece: Box) -> None:
    last = rules[-1] if rules else None
    if last and abs(last.top - piece.top) < 0.1 and -5 < piece.x0 - last.x1 < 1:
        rules[-1] = last.union(piece)
    else:
        rules.append(piece)


def _is_glyph(textpage: Any, index: int) -> bool:
    """Whether what reads as a space is a bracket: the code of one in TeX's font of large
    symbols."""
    fonts = ctypes.create_string_buffer(256)
    length = raw.FPDFText_GetFontInfo(textpage, index, fonts, len(fonts), ctypes.c_int())
    font = fonts.raw[: max(0, min(length, len(fonts)) - 1)].decode("utf-8", "replace")
    if not EXTENSIBLE_FONT.match(font.split("+")[-1]):
        return False
    x0, x1, y0, y1 = (ctypes.c_double() for _ in range(4))
    raw.FPDFText_GetCharBox(textpage, index, x0, x1, y0, y1)
    return y1.value - y0.value > 0


def _read_objects(page: pdfium.PdfPage, left: float, high: float, result: Page) -> None:
    from .figures import visible_bounds  # `figures` builds on this module.

    def add(bounds: Box) -> None:
        # `bounds` is in PDF coordinates: `top` is the lower edge.
        box = Box(
            max(bounds.x0 - left, 0),
            max(high - bounds.bottom, 0),
            min(bounds.x1 - left, result.width),
            min(high - bounds.top, result.height),
        )
        if box.width < 0 or box.height < 0 or (box.width < 1 and box.height < 1):
            return
        if box.width > 0.95 * result.width and box.height > 0.95 * result.height:
            return  # A page background.
        if box.height < 2.5 and box.width > 15:
            result.rules.append(box)
        else:
            result.graphics.append(box)

    for inside in visible_bounds(page):
        whole = inside[0]
        for box in inside[1:]:
            whole = whole.union(box)
        # An included figure counts as one drawing; a form around the whole page does not.
        if whole.width > 0.6 * result.width and whole.height > 0.6 * result.height:
            for box in inside:
                add(box)
        else:
            add(whole)
