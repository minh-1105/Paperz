"""Where each translatable unit sits on its pages, and taking that text off the pages.

The app writes a translation into the same boxes the original text took (a translated PDF
with the paper's own layout, architecture.md section 5.4). `regions` records the boxes while
the paper is parsed; `strip` removes the text inside them from a copy of the PDF.

Coordinates are in points with the origin at the top left of the visible page, as in
`chars.py`.
"""

import logging
from collections import Counter
from dataclasses import dataclass
from io import BytesIO
from pathlib import Path
from statistics import median
from typing import Literal

import pypdfium2 as pdfium
import pypdfium2.raw as raw
from pydantic import Field
from pypdf import PdfReader, PdfWriter

from . import schema
from .chars import Box
from .figures import (
    MAX_FORM_DEPTH,
    Matrix,
    PageObject,
    bounds_of,
    compose,
    form_objects,
    matrix_of,
)
from .layout import Line
from .runs import address, glyphs_of
from .unshow import Drawing, shown, unshow

logger = logging.getLogger(__name__)

# How far, in font sizes, a text object's centre may lie outside a region and still be in it.
MARGIN = 0.3
# How far (points) a white box goes past the text it covers: smooth edges reach outside it.
COVER_EDGE = 0.5


class Region(schema.Model):
    """Consecutive lines of a unit in one column of one page."""

    page: int = Field(ge=1)
    x0: float
    top: float
    x1: float
    bottom: float
    size: float = Field(gt=0)
    """The font size of most of the text."""
    indent: float = Field(default=0, ge=0)
    """How far the first line starts right of `x0`, e.g. after a bullet that stays."""
    lines: int = Field(ge=1)
    bold: bool = False
    color: str | None = None
    """`RRGGBB` of most of the text, if it is not black (white on a dark bar)."""


class Drawn(schema.Model):
    """How a figure label (`fig.l1`) is drawn, for writing its translation in its place."""

    rotation: int = 0
    """Counter-clockwise degrees: 0, 90, 180 or 270."""
    align: Literal["left", "center"] = "center"
    before: float = Field(default=0, ge=0)
    """Free room (points) before the label along its line: no ink, no other label."""
    after: float = Field(default=0, ge=0)
    in_line: bool = False
    """The label is text in a line with others: a table's cell, a line of an algorithm."""


class UnitLayout(schema.Model):
    id: str
    """A block ID, a section's heading ID (`s3.h`) or a figure label's ID (`b4.l1`)."""
    regions: list[Region]
    label: str | None = None
    """What the page shows before the unit's text but is not part of it: a caption's label
    (`Figure 2:`), a heading's number (`2.1`) or a list item's bullet (`•`)."""
    drawn: Drawn | None = None
    """Only for a figure label."""


class ContentsEntry(schema.Model):
    """A line of the paper's table of contents, which is not in the Document: the app sets the
    translation of what it lists there."""

    region: Region
    text: str
    """What it lists, as printed; or the title of the table (`Contents`)."""
    unit: str | None = None
    """The unit it lists: a section's heading or a figure or table, by its caption."""
    number: str | None = None
    start: float = Field(default=0, ge=0)
    """How far the text starts right of the number (points)."""
    page: str | None = None
    dots: bool = False
    title: bool = False


class PageSize(schema.Model):
    width: float
    height: float


class Layout(schema.Model):
    pages: list[PageSize]
    units: list[UnitLayout]
    contents: list[ContentsEntry] = []


def regions(lines: list[Line]) -> list[Region]:
    """The regions of a unit's lines, in reading order."""
    groups: list[list[Line]] = []
    for line in lines:
        last = groups[-1][-1] if groups else None
        if (
            last is None
            or last.page != line.page
            or last.column != line.column
            or line.base - last.base > 3 * max(line.size, last.size)  # Around a quote.
        ):
            groups.append([line])
        else:
            groups[-1].append(line)
    out: list[Region] = []
    for group in groups:
        x0 = min(line.box.x0 for line in group)
        # A unit's last or only line may be short: the column is the room it had.
        x1 = max(max(line.box.x1, line.right) for line in group)
        out.append(
            Region(
                page=group[0].page,
                x0=round(x0, 2),
                top=round(min(line.box.top for line in group), 2),
                x1=round(x1, 2),
                bottom=round(max(line.box.bottom for line in group), 2),
                size=round(median(line.size for line in group), 2),
                indent=round(max(group[0].box.x0 - x0, 0), 2),
                lines=len(group),
                bold=sum(line.share("bold") for line in group) / len(group) > 0.6,
                color=_color(group),
            )
        )
    return out


def _color(lines: list[Line]) -> str | None:
    """The colour of most of the text, unless it is black or nearly."""
    colors = Counter(c.color for line in lines for c in line.glyphs)
    color, count = colors.most_common(1)[0]
    nearly_black = max(color >> 16, color >> 8 & 0xFF, color & 0xFF) < 0x50
    if nearly_black or count < 0.6 * colors.total():
        return None
    return f"{color:06X}"


class StripResult(schema.Model):
    removed: int
    """Text objects taken off the pages."""
    pages: int
    """Pages that changed."""


@dataclass(slots=True)
class _Page:
    """What to take off a page."""

    drawing: Drawing
    covers: list[Box]
    """The boxes of what is inside forms, to cover if it cannot be taken off. In PDF
    coordinates: `top` is the lower edge."""


def strip(source: Path, target: Path, boxes: list[Region]) -> StripResult:
    """Writes `source` to `target` without the text objects inside `boxes`, those of included
    figures (form XObjects) too, and without the bars of fractions among them.

    A text object counts as inside when its centre is, give or take `MARGIN` font sizes.
    """
    by_page: dict[int, list[Region]] = {}
    for box in boxes:
        by_page.setdefault(box.page, []).append(box)
    data = source.read_bytes()
    pdf = pdfium.PdfDocument(data)
    chosen: dict[int, _Page] = {}
    try:
        for number, page_boxes in sorted(by_page.items()):
            if number <= len(pdf):
                found = _choose(pdf, number, page_boxes)
                if found.drawing.count():
                    chosen[number] = found
        written, left_over = _unshow(pdf, data, chosen) if chosen else (data, {})
    finally:
        pdf.close()
    if left_over:
        written = _regenerate(written, left_over)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(written)
    removed = sum(found.drawing.count() for found in chosen.values())
    return StripResult(removed=removed, pages=len(chosen))


def _choose(pdf: pdfium.PdfDocument, number: int, boxes: list[Region]) -> _Page:
    """What page `number` draws, with the text inside `boxes` marked."""
    page = pdf[number - 1]
    left, _, _, high = page.get_cropbox() or page.get_mediabox() or (0, 0, 612, 792)
    covers: list[Box] = []
    glyphs = glyphs_of(page)

    def on_page(box: Region) -> Box:
        """`box` with its margin, in PDF coordinates."""
        margin = MARGIN * box.size
        return Box(
            box.x0 + left - margin,
            high - box.bottom - margin,
            box.x1 + left + margin,
            high - box.top + margin,
        )

    areas = [on_page(box) for box in boxes]
    lines_in = [
        Box(box.x0 + left - 1, high - box.bottom, box.x1 + left + 1, high - box.top)
        for box in boxes
    ]

    def reaches_out(bounds: Box) -> list[Box]:
        """The areas that `bounds` is on a line with but goes beyond."""
        y = (bounds.top + bounds.bottom) / 2
        return [
            a
            for a in areas
            if a.top <= y <= a.bottom
            and bounds.x0 < a.x1
            and bounds.x1 > a.x0
            and (bounds.x0 < a.x0 or bounds.x1 > a.x1)
        ]

    def walk(objects: list[PageObject], outer: Matrix | None, depth: int) -> Drawing:
        drawing = Drawing(bars_in=lines_in)
        if outer is not None:
            drawing.place = outer
        for obj in objects:
            kind = raw.FPDFPageObj_GetType(obj)
            if kind == raw.FPDF_PAGEOBJ_FORM:
                inner = matrix_of(obj) if outer is None else compose(matrix_of(obj), outer)
                drawing.forms.append(
                    walk(form_objects(obj), inner, depth + 1)
                    if depth < MAX_FORM_DEPTH
                    else Drawing()
                )
            elif kind == raw.FPDF_PAGEOBJ_TEXT:
                bounds = bounds_of(obj, outer)
                own = glyphs.get(address(obj), [])
                if bounds is not None and outer is None and own and reaches_out(bounds):
                    drawing.split[len(drawing.texts)] = own
                if bounds is not None:
                    x = (bounds.x0 + bounds.x1) / 2 - left
                    y = high - (bounds.top + bounds.bottom) / 2
                    if any(_inside(x, y, box) for box in boxes):
                        drawing.remove.add(len(drawing.texts))
                        if outer is not None:
                            covers.append(bounds)
                drawing.texts.append(shown(obj))
        return drawing

    try:
        drawing = walk([o.raw for o in page.get_objects(max_depth=1)], None, 0)
        drawing.areas = areas
        return _Page(drawing, covers)
    finally:
        page.close()


def _unshow(
    pdf: pdfium.PdfDocument, data: bytes, chosen: dict[int, _Page]
) -> tuple[bytes, dict[int, _Page]]:
    """`data` without the chosen text, and what is left on the pages that could not be
    edited."""
    try:
        reader = PdfReader(BytesIO(data))
        if reader.is_encrypted:
            plain = BytesIO()
            pdf.save(plain, flags=raw.FPDF_REMOVE_SECURITY)
            reader = PdfReader(plain)
        writer = PdfWriter(clone_from=reader)
        left_over = {
            number: found
            for number, found in chosen.items()
            if not unshow(writer, number, found.drawing)
        }
        out = BytesIO()
        writer.write(out)
        if left_over:
            logger.warning("the content of pages %s is not as expected", sorted(left_over))
        return out.getvalue(), left_over
    except Exception:  # pypdf raises many kinds of errors on a damaged file
        logger.warning("the page content could not be edited; writing it again", exc_info=True)
        return data, chosen


def _regenerate(data: bytes, chosen: dict[int, _Page]) -> bytes:
    """`data` without the chosen text objects, the content of their pages written by PDFium,
    which can lose other things (see `unshow`). It cannot change a form: what is inside one
    is covered in white."""
    pdf = pdfium.PdfDocument(data)
    try:
        for number, found in chosen.items():
            page = pdf[number - 1]
            objects = list(page.get_objects(filter=[raw.FPDF_PAGEOBJ_TEXT], max_depth=1))
            for i in found.drawing.remove:
                page.remove_obj(objects[i])
                objects[i].close()
            for box in found.covers:
                cover = raw.FPDFPageObj_CreateNewRect(
                    box.x0 - COVER_EDGE,
                    box.top - COVER_EDGE,
                    box.width + 2 * COVER_EDGE,
                    box.height + 2 * COVER_EDGE,
                )
                raw.FPDFPageObj_SetFillColor(cover, 255, 255, 255, 255)
                raw.FPDFPath_SetDrawMode(cover, raw.FPDF_FILLMODE_WINDING, False)
                raw.FPDFPage_InsertObject(page, cover)
            page.gen_content()
            page.close()
        out = BytesIO()
        pdf.save(out)
        return out.getvalue()
    finally:
        pdf.close()


def _inside(x: float, y: float, box: Region) -> bool:
    margin = MARGIN * box.size
    return box.x0 - margin <= x <= box.x1 + margin and box.top - margin <= y <= box.bottom + margin
