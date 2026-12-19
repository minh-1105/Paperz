"""Where each translatable unit sits on its pages, and taking that text off the pages.

The app writes a translation into the same boxes the original text took (a translated PDF
with the paper's own layout, architecture.md section 5.4). `regions` records the boxes while
the paper is parsed; `strip` removes the text inside them from a copy of the PDF.

Coordinates are in points with the origin at the top left of the visible page, as in
`chars.py`.
"""

from pathlib import Path
from statistics import median
from typing import Literal

import pypdfium2 as pdfium
import pypdfium2.raw as raw
from pydantic import Field

from . import schema
from .layout import Line

# How far, in font sizes, a text object's centre may lie outside a region and still be in it.
MARGIN = 0.3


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


class Drawn(schema.Model):
    """How a figure label (`fig.l1`) is drawn, for writing its translation in its place."""

    rotation: int = 0
    """Counter-clockwise degrees: 0, 90, 180 or 270."""
    align: Literal["left", "center"] = "center"
    before: float = Field(default=0, ge=0)
    """Free room (points) before the label along its line: no ink, no other label."""
    after: float = Field(default=0, ge=0)
    in_form: bool = False
    """The text is inside an included figure (a form XObject), which `strip` leaves alone:
    the translation must cover it."""


class UnitLayout(schema.Model):
    id: str
    """A block ID, a section's heading ID (`s3.h`) or a figure label's ID (`b4.l1`)."""
    regions: list[Region]
    label: str | None = None
    """What the page shows before the unit's text but is not part of it: a caption's label
    (`Figure 2:`), a heading's number (`2.1`) or a list item's bullet (`•`)."""
    drawn: Drawn | None = None
    """Only for a figure label."""


class PageSize(schema.Model):
    width: float
    height: float


class Layout(schema.Model):
    pages: list[PageSize]
    units: list[UnitLayout]


def regions(lines: list[Line]) -> list[Region]:
    """The regions of a unit's lines, in reading order."""
    groups: list[list[Line]] = []
    for line in lines:
        last = groups[-1][-1] if groups else None
        if last is None or last.page != line.page or last.column != line.column:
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
            )
        )
    return out


class StripResult(schema.Model):
    removed: int
    """Text objects taken off the pages."""
    pages: int
    """Pages that changed."""


def strip(source: Path, target: Path, boxes: list[Region]) -> StripResult:
    """Writes `source` to `target` without the text objects inside `boxes`.

    A text object counts as inside when its centre is, give or take `MARGIN` font sizes.
    Text in form XObjects is left alone.
    """
    pdf = pdfium.PdfDocument(source.read_bytes())
    removed = 0
    changed = 0
    try:
        by_page: dict[int, list[Region]] = {}
        for box in boxes:
            by_page.setdefault(box.page, []).append(box)
        for number, page_boxes in sorted(by_page.items()):
            if number > len(pdf):
                continue
            page = pdf[number - 1]
            left, _, _, high = page.get_cropbox() or page.get_mediabox() or (0, 0, 612, 792)
            objects = list(page.get_objects(filter=[raw.FPDF_PAGEOBJ_TEXT], max_depth=1))
            count = 0
            for obj in objects:
                x0, y0, x1, y1 = obj.get_bounds()
                x = (x0 + x1) / 2 - left
                y = high - (y0 + y1) / 2
                if any(_inside(x, y, box) for box in page_boxes):
                    page.remove_obj(obj)
                    obj.close()
                    count += 1
            if count:
                page.gen_content()
                changed += 1
                removed += count
            page.close()
        target.parent.mkdir(parents=True, exist_ok=True)
        pdf.save(target)
    finally:
        pdf.close()
    return StripResult(removed=removed, pages=changed)


def _inside(x: float, y: float, box: Region) -> bool:
    margin = MARGIN * box.size
    return box.x0 - margin <= x <= box.x1 + margin and box.top - margin <= y <= box.bottom + margin
