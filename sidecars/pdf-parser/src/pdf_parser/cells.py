"""The words in a table's cells and in the lines of an algorithm, as units to translate.

Each is a label like the words of a figure: its translation is set where it stands. A cell
written on several lines is one unit.
"""

import re
from dataclasses import dataclass
from statistics import median
from typing import Literal

from .chars import BAD, SPACE, Box, Page
from .figures import is_words
from .layout import Line, split_cells

LINE_NUMBER = re.compile(r"^\(?\d{1,3}\s*[:.)]?(?=\s)\s*")
# Between a unit and what stands beside it, in font sizes.
GAP = 0.4


@dataclass(slots=True)
class Cell:
    lines: list[Line]
    box: Box
    align: Literal["left", "center"] = "left"
    before: float = 0
    after: float = 0

    @property
    def size(self) -> float:
        return median(line.size for line in self.lines)


def table_cells(page: Page, region: Box, rows: list[Line]) -> list[Cell]:
    """The cells of a table that hold words. `rows` are its lines, in any order."""
    pieces = [c for row in rows for c in split_cells(row) if c.text.strip(f"{BAD} ")]
    if not pieces:
        return []
    levels = _levels(pieces)
    steps = [
        b[0].base - a[0].base
        for a, b in zip(levels, levels[1:], strict=False)
        if not any(a[0].base < r.top < b[0].base for r in page.rules)
    ]
    size = median(p.size for p in pieces)
    steps = [s for s in steps if s < 3 * size]
    closest = min(steps, default=0)
    # Rows further apart than the lines within a cell.
    spaced = max(steps, default=0) > 1.2 * closest
    cells: list[Cell] = []
    open_: list[Cell] = []
    count = 0
    for level in levels:
        found: list[Cell] = []
        for piece in level:
            above = next(
                (
                    c
                    for c in open_
                    if _wraps(c.lines[-1], piece, pieces)
                    and not _heads(c.lines[-1], piece, open_, level)
                    and not _ruled_off(page, c.lines[-1], piece)
                    and (
                        piece.text[0].islower()
                        or len(level) < count
                        or (spaced and piece.base - c.lines[-1].base < 1.1 * closest)
                    )
                ),
                None,
            )
            if above is None:
                cells.append(Cell([piece], piece.box))
                found.append(cells[-1])
            else:
                above.lines.append(piece)
                above.box = above.box.union(piece.box)
                found.append(above)
        # The rest of a wrapped cell stands alone under a full row.
        count = max(count, len(level)) if all(len(c.lines) > 1 for c in found) else len(level)
        open_ = found
    for cell in cells:
        lined_up = any(o is not cell and abs(o.box.x0 - cell.box.x0) < 1 for o in cells)
        centred = any(
            o is not cell and abs(_centre(o.box) - _centre(cell.box)) < 0.6 for o in cells
        )
        cell.align = "center" if centred and not lined_up else "left"
    return _with_room(page, region, [c for c in cells if _has_words(c)], cells)


def algorithm_lines(page: Page, region: Box, lines: list[Line]) -> list[Cell]:
    """The lines of an algorithm that hold words, without their numbers."""
    cells: list[Cell] = []
    numbered = sum(LINE_NUMBER.match(x.text) is not None for x in lines) > 0.4 * len(lines)
    for line in sorted(lines, key=lambda x: (round(x.base), x.box.x0)):
        copy = Line(list(line.chars), line.page, line.left, line.right, line.column)
        number = LINE_NUMBER.match(copy.text) if numbered else None
        if number:
            if not copy.drop_start(number.end()):
                continue
        elif numbered and cells:
            last = cells[-1].lines[-1]
            if _full(last, region) and 0 < copy.base - last.base < 1.5 * copy.size:
                cells[-1].lines.append(copy)
                cells[-1].box = cells[-1].box.union(copy.box)
                continue
        cells.append(Cell([copy], copy.box))
    return _with_room(page, region, [c for c in cells if _has_words(c)], cells)


def stand_alone(cell: Cell, found: list[Box]) -> bool:
    """Whether the runs of text `found` on the page (`runs.text_runs`) draw the cell and
    nothing else: only then can its text be taken off without that of its neighbours."""
    reach = 0.3 * cell.size
    box = cell.box
    inside = [
        p
        for p in found
        if box.x0 - reach <= _centre(p) <= box.x1 + reach
        and box.top - reach <= (p.top + p.bottom) / 2 <= box.bottom + reach
    ]
    if not inside:
        return False
    x0, x1 = min(p.x0 for p in inside), max(p.x1 for p in inside)
    slack = 0.5 * cell.size
    return abs(x0 - box.x0) < slack and abs(x1 - box.x1) < slack


def _levels(pieces: list[Line]) -> list[list[Line]]:
    """`pieces` in rows, by baseline."""
    levels: list[list[Line]] = []
    for piece in sorted(pieces, key=lambda p: p.base):
        if levels and piece.base - levels[-1][0].base < 0.4 * piece.size:
            levels[-1].append(piece)
        else:
            levels.append([piece])
    return levels


def _wraps(above: Line, below: Line, pieces: list[Line]) -> bool:
    """Whether `below` can be the next line of the cell `above` is in: it is set the same way,
    and its first word had no room after `above`."""
    size = above.size
    if (
        abs(below.size - size) > 0.05 * size
        or not 0.8 * size < below.base - above.base < 1.45 * size
        or (above.share("bold") > 0.9) != (below.share("bold") > 0.9)
    ):
        return False
    a, b = above.box, below.box
    left = abs(a.x0 - b.x0) < 1
    if not left and abs(_centre(a) - _centre(b)) > 0.3 * size:
        return False
    if above.text.endswith("-") and below.text[0].islower():
        return True
    if left:
        room = max(p.box.x1 for p in pieces if abs(p.box.x0 - a.x0) < 1) - a.x1
    else:
        same = [p.box.width for p in pieces if abs(_centre(p.box) - _centre(a)) < 0.3 * size]
        room = max(same) - a.width
    word: list[float] = []
    for char in below.chars:
        if char is SPACE:
            break
        word += [char.x0, char.x1]
    return max(word) - min(word) + 0.2 * size > room


def _heads(above: Line, below: Line, upper: list[Cell], level: list[Line]) -> bool:
    """Whether `above` is the title of several columns, of which `below` is the first: another
    column starts beside `below` with nothing over it."""
    if below.text[0].islower() or abs(above.box.x0 - below.box.x0) > 1:
        return False
    end = min((c.box.x0 for c in upper if c.box.x0 > above.box.x1), default=float("inf"))
    return any(below.box.x1 < p.box.x0 < end - 1 for p in level)


def _ruled_off(page: Page, above: Line, below: Line) -> bool:
    return any(
        above.base < r.top < below.base and r.x0 < below.box.x1 and r.x1 > below.box.x0
        for r in page.rules
    )


def _full(line: Line, region: Box) -> bool:
    """Whether the line reaches (nearly) the end of its room."""
    return line.box.x1 > region.x1 - 6 * line.size


def _has_words(cell: Cell) -> bool:
    if all(line.share("mono") > 0.8 for line in cell.lines):
        return False
    words = " ".join("".join(" " if c.math else c.text for c in line.chars) for line in cell.lines)
    # `ff`, the index of a symbol, is no word.
    return is_words(words) and re.search(r"[A-Za-zÀ-ɏ]{3}|\bNo\b", words) is not None


def _with_room(page: Page, region: Box, chosen: list[Cell], cells: list[Cell]) -> list[Cell]:
    """`chosen` with the free room on both sides: up to the next cell, the next vertical line
    or the end of the table."""
    walls = [g for g in page.graphics if g.width < 2 and g.height > 4]
    for cell in chosen:
        box = cell.box
        beside = [
            (b, growing)
            for b, growing in [(c.box, _growing(c, chosen)) for c in cells if c is not cell]
            + [(w, "") for w in walls]
            if b.top < box.bottom - 1 and b.bottom > box.top + 1
        ]
        # Two cells that both grow into the room between them get half of it each.
        low = max(
            (
                (b.x1 + box.x0) / 2 if "right" in growing else b.x1
                for b, growing in beside
                if _centre(b) < box.x0
            ),
            default=region.x0,
        )
        high = min(
            (
                (b.x0 + box.x1) / 2 if "left" in growing else b.x0
                for b, growing in beside
                if _centre(b) > box.x1
            ),
            default=region.x1,
        )
        gap = GAP * cell.size
        cell.before = round(max(box.x0 - low - gap, 0), 2)
        cell.after = round(max(high - box.x1 - gap, 0), 2)
    return chosen


def _growing(cell: Cell, chosen: list[Cell]) -> str:
    """The sides on which the cell's translation may take more room."""
    if not any(c is cell for c in chosen):
        return ""
    return "left right" if cell.align == "center" else "right"


def _centre(box: Box) -> float:
    return (box.x0 + box.x1) / 2
