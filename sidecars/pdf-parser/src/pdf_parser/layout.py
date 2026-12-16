"""From characters to lines in reading order."""

import re
from collections import Counter
from dataclasses import dataclass, field
from statistics import median

from .chars import SPACE, Box, Char, Page

# A wider gap, in font sizes, separates columns or table cells.
CELL_GAP = 1.35
# ...except after a full stop in a justified line, where TeX stretches the space most.
SENTENCE_GAP = 3.0


@dataclass(slots=True)
class Line:
    """Characters on one baseline, within one column."""

    chars: list[Char]
    page: int
    left: float = 0
    """The left edge of the column the line is in."""
    right: float = 0
    column: int = 0
    """Columns of the paper in reading order, counted over all pages."""
    size: float = field(init=False)
    base: float = field(init=False)
    box: Box = field(init=False)

    def __post_init__(self) -> None:
        self.refresh()

    def refresh(self) -> None:
        glyphs = self.glyphs
        sizes = Counter[float]()
        for c in glyphs:
            sizes[round(c.size, 1)] += 1
        most = max(sizes.values())
        # On a tie, scripts must not win over the letters they belong to.
        self.size = max(s for s, n in sizes.items() if n == most)
        self.base = median(c.base for c in glyphs if round(c.size, 1) == self.size)
        self.box = Box(
            min(c.x0 for c in glyphs),
            self.base - 0.8 * self.size,
            max(c.x1 for c in glyphs),
            self.base + 0.25 * self.size,
        )

    @property
    def glyphs(self) -> list[Char]:
        return [c for c in self.chars if c is not SPACE]

    @property
    def text(self) -> str:
        return "".join(c.text for c in self.chars).strip()

    def drop_start(self, count: int) -> bool:
        """Removes the first `count` characters; `False` (and no change) if none are left."""
        rest = self.chars[count:]
        while rest and rest[0] is SPACE:
            rest = rest[1:]
        if not rest:
            return False
        self.chars = rest
        self.refresh()
        return True

    def share(self, attribute: str) -> float:
        """The share of characters that are `bold`, `math` or `mono`."""
        glyphs = self.glyphs
        return sum(getattr(c, attribute) for c in glyphs) / len(glyphs)


def split_lines(page: Page) -> list[Line]:
    """Pieces of lines, cut where the gap is wide or the text jumps."""
    pieces: list[list[Char]] = []
    current: list[Char] = []
    base = size = 0.0
    previous: Char | None = None
    space = False
    for char in page.chars:
        if char is SPACE:
            space = True
            continue
        if previous is not None:
            reference = max(char.size, size)
            gap = char.x0 - previous.x1
            # Scripts are set over each other: the second starts left of the first's end.
            back = 2.5 if char.size < 0.85 * size or previous.size < 0.85 * size else 0.6
            ligature = (char.x0, char.x1, char.base) == (previous.x0, previous.x1, previous.base)
            same = ligature or (
                abs(char.base - base) < 0.5 * reference
                and -back * reference < gap < CELL_GAP * reference
            )
            if not same:
                pieces.append(current)
                current = []
                size = 0
            elif _is_space(gap / reference, space, char, previous):
                current.append(SPACE)
        if char.size > size:
            base, size = char.base, char.size
        current.append(char)
        previous, space = char, False
    if current:
        pieces.append(current)
    return [Line(chars, page.number) for chars in pieces]


def _is_space(gap: float, seen: bool, char: Char, previous: Char) -> bool:
    """Whether a gap (in font sizes) separates words. `seen`: PDFium reports a space."""
    if char.mono and previous.mono:
        return gap > 0.5  # Narrow letters such as `.` leave wide gaps.
    if abs(char.size - previous.size) > 0.15 * max(char.size, previous.size):
        return gap > 0.2  # PDFium also reports a space before scripts.
    if previous.text in ".," and char.text.isdigit():
        return gap > 0.2  # `4.1`
    return gap > 0.22 or (seen and gap > 0.06)


def split_cells(line: Line) -> list[Line]:
    """Cuts a line of a table at gaps wider than a space."""
    pieces: list[list[Char]] = [[]]
    previous: Char | None = None
    for char in line.chars:
        if char is not SPACE:
            if previous and char.x0 - previous.x1 > 0.7 * line.size:
                pieces.append([])
            previous = char
        pieces[-1].append(char)
    return [Line(chars, line.page) for chars in pieces]


def order_lines(page: Page, pieces: list[Line], first_column: int) -> list[Line]:
    """Finds the columns, joins the pieces of each line and puts the lines in reading order.

    A line across both columns (a title, a wide figure's caption) ends the columns
    above it. `first_column` numbers the page's first column.
    """
    if not pieces:
        return []
    wide = [p for p in pieces if p.box.width > 0.25 * page.width] or pieces
    left = min(p.box.x0 for p in wide)
    right = max(p.box.x1 for p in wide)
    middle = (left + right) / 2

    def side(piece: Line) -> int:
        if piece.box.x1 <= middle + 2:
            return 1
        return 2 if piece.box.x0 >= middle - 2 else 0

    sides = Counter(side(p) for p in wide)
    two_columns = min(sides[1], sides[2]) >= 4 and sides[0] < sides[1] + sides[2]

    if not two_columns:
        for p in pieces:
            p.left, p.right, p.column = left, right, first_column
        return _join_rows(pieces)

    column_right = max(p.box.x1 for p in wide if side(p) == 1)
    column_left = min(p.box.x0 for p in wide if side(p) == 2)
    for p in pieces:
        p.left, p.right = {0: (left, right), 1: (left, column_right), 2: (column_left, right)}[
            side(p)
        ]
    ordered: list[Line] = []
    column = first_column
    band: list[Line] = []

    def flush() -> None:
        nonlocal column
        for number in (1, 2):
            lines = [p for p in band if side(p) == number]
            for p in lines:
                p.column = column
            if lines:
                ordered.extend(_join_rows(lines))
                column += 1
        band.clear()

    across = _join_rows([p for p in pieces if side(p) == 0])
    rest = sorted((p for p in pieces if side(p) != 0), key=lambda p: p.base)
    for line in across:
        while rest and rest[0].base < line.base - 0.3 * line.size:
            band.append(rest.pop(0))
        if band:
            flush()
        line.column = column
        ordered.append(line)
        if rest and rest[0].base > line.base:
            column += 1
    band.extend(rest)
    flush()
    return ordered


def _join_rows(pieces: list[Line]) -> list[Line]:
    """Joins pieces on one baseline unless a wide gap separates them; top to bottom."""
    rows: list[Line] = []
    for piece in sorted(pieces, key=lambda p: (round(p.base), p.box.x0)):
        for row in reversed(rows[-8:]):
            size = max(row.size, piece.size)
            gap = piece.box.x0 - row.box.x1
            wide = SENTENCE_GAP if _justified(row, piece, size) else CELL_GAP
            if abs(row.base - piece.base) < 0.2 * size and -0.2 * size < gap < wide * size:
                row.chars = [*row.chars, SPACE, *piece.chars]
                row.refresh()
                break
        else:
            rows.append(piece)
    return sorted(rows, key=lambda r: (round(r.base), r.box.x0))


def _justified(row: Line, piece: Line, size: float) -> bool:
    """Whether `row` and `piece` are one justified line of text, cut after a sentence:
    `row` starts at the column's left edge (or a paragraph's indent), `piece` ends at its
    right edge, and `row` ends a sentence."""
    if row.right <= row.left:
        return False
    starts = row.box.x0 < row.left + 2 * size
    ends = piece.box.x1 > row.right - 0.3 * size
    return starts and ends and re.search(r"[.?!:;][)\]”’\"']?$", row.text) is not None


def running_lines(pages: list[list[Line]], heights: list[float]) -> set[int]:
    """The `id`s of page headers, footers and page numbers."""
    candidates: dict[tuple[bool, str], list[Line]] = {}
    found: set[int] = set()
    for lines, height in zip(pages, heights, strict=True):
        if not lines:
            continue
        ends = (min(line.base for line in lines), max(line.base for line in lines))
        for line in lines:
            at_top = line.base < 0.1 * height
            if not (at_top or line.base > 0.88 * height or line.base in ends):
                continue
            text = re.sub(r"\d+", "#", line.text)
            if line.base in ends and re.fullmatch(r"[-–— ]*(#|[ivxl]+)[-–— ]*", text):
                found.add(id(line))
            elif at_top or line.base > 0.88 * height:
                candidates.setdefault((at_top, text), []).append(line)
    enough = 2 if len(pages) < 4 else 3
    for lines in candidates.values():
        if len({line.page for line in lines}) >= enough:
            found.update(id(line) for line in lines)
    return found
