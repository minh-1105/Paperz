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
    aside: bool = False
    """In the margin, beside the text."""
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
        """The share of characters that are `bold`, `italic`, `math` or `mono`."""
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

    A line across the columns (a title, a wide figure's caption) ends the columns above it.
    What stands in the margin beside the text comes last, marked `aside`. `first_column`
    numbers the page's first column.
    """
    if not pieces:
        return []
    beside = _asides(page, pieces)
    if beside:
        ids = {id(p) for p in beside}
        ordered = _in_columns(page, [p for p in pieces if id(p) not in ids], first_column)
        left, right = min(p.box.x0 for p in beside), max(p.box.x1 for p in beside)
        column = max((p.column for p in ordered), default=first_column) + 1
        for p in beside:
            p.left, p.right, p.column, p.aside = left, right, column, True
        return ordered + _join_rows(beside)
    return _in_columns(page, pieces, first_column)


def _asides(page: Page, pieces: list[Line]) -> list[Line]:
    """The lines of a narrow column in the left margin, beside text that starts further right:
    how to cite the paper, dates, who paid for it."""
    left = min(p.box.x0 for p in pieces)
    right = max(p.box.x1 for p in pieces)
    middle = (left + right) / 2
    main = [
        p
        for p in pieces
        if p.box.x0 < middle - 2 and p.box.x1 > middle + 2 and p.box.width > 0.35 * page.width
    ]
    if len(main) < 4:
        return []
    start = Counter(round(p.box.x0) for p in main).most_common(1)[0][0]
    main = [p for p in main if abs(p.box.x0 - start) < 2]
    if len(main) < 4 or start - left < 0.1 * page.width:
        return []
    top, bottom = min(p.base for p in main), max(p.base for p in main)
    beside = [
        p
        for p in pieces
        if p.box.x1 < start - 0.4 * p.size and top - p.size < p.base < bottom + 2 * p.size
    ]
    if len(beside) < 4:
        return []
    # The first column of a table has its cells on the lines of the others.
    level = sum(any(abs(p.base - m.base) < 0.8 for m in main) for p in beside)
    room = max(p.box.x1 for p in beside) - min(p.box.x0 for p in beside)
    if level > 0.5 * len(beside) or room < 0.1 * page.width:
        return []
    return beside


def _gutters(page: Page, pieces: list[Line]) -> list[float]:
    """Where the text columns of the page are divided; empty for one column."""
    wide = [p for p in pieces if p.box.width > 0.25 * page.width] or pieces
    left = min(p.box.x0 for p in wide)
    right = max(p.box.x1 for p in wide)
    # First three: the middle one of them would pass for lines across two.
    third = (right - left) / 3
    cuts = [left + third, left + 2 * third]
    full = [p for p in pieces if p.box.width > 0.8 * (third - 2 * p.size)]
    sides = Counter(_side(p, cuts) for p in full)
    if min(sides[n] for n in (1, 2, 3)) >= 8 and sides[0] < 0.25 * len(full):
        return cuts
    middle = (left + right) / 2
    sides = Counter(_side(p, [middle]) for p in wide)
    if min(sides[1], sides[2]) >= 4 and sides[0] < sides[1] + sides[2]:
        return [middle]
    return []


def _side(piece: Line, cuts: list[float]) -> int:
    """The column `piece` is in, counted from 1; 0 if it is across several."""
    edges = [float("-inf"), *cuts, float("inf")]
    for number in range(1, len(edges)):
        if piece.box.x0 >= edges[number - 1] - 2 and piece.box.x1 <= edges[number] + 2:
            return number
    return 0


def _in_columns(page: Page, pieces: list[Line], first_column: int) -> list[Line]:
    if not pieces:
        return []
    wide = [p for p in pieces if p.box.width > 0.25 * page.width] or pieces
    left = min(p.box.x0 for p in wide)
    right = max(p.box.x1 for p in wide)
    cuts = _gutters(page, pieces)
    if not cuts:
        # Text set in from what else is on the page, such as a wide table or the page's head.
        long = [p for p in wide if p.box.width > 0.45 * page.width]
        starts = Counter(round(p.box.x0) for p in long).most_common(1)
        margin = starts[0][0] - 0.5 if starts and starts[0][1] >= 0.5 * len(long) else left
        for p in pieces:
            p.left = margin if p.box.x0 > margin - 1.5 else left
            p.right, p.column = right, first_column
        return _join_rows(pieces)

    sides = {id(p): _side(p, cuts) for p in pieces}
    _add_last_lines(pieces, sides)
    numbers = range(1, len(cuts) + 2)
    extents = {0: (left, right)}
    for number in numbers:
        inside = [p for p in wide if sides[id(p)] == number] or [
            p for p in pieces if sides[id(p)] == number
        ]
        if inside:
            low = left if number == 1 else min(p.box.x0 for p in inside)
            high = right if number == numbers[-1] else max(p.box.x1 for p in inside)
            extents[number] = (low, high)
    for p in pieces:
        p.left, p.right = extents[sides[id(p)]]
    ordered: list[Line] = []
    column = first_column
    band: list[Line] = []

    def flush() -> None:
        nonlocal column
        for number in numbers:
            lines = [p for p in band if sides[id(p)] == number]
            for p in lines:
                p.column = column
            if lines:
                ordered.extend(_join_rows(lines))
                column += 1
        band.clear()

    across = _join_rows([p for p in pieces if sides[id(p)] == 0])
    rest = sorted((p for p in pieces if sides[id(p)] != 0), key=lambda p: p.base)
    after_across = False
    for line in across:
        while rest and rest[0].base < line.base - 0.3 * line.size:
            band.append(rest.pop(0))
        if band:
            if after_across:
                column += 1
            flush()
        line.column = column
        ordered.append(line)
        after_across = True
    band.extend(rest)
    if after_across:
        column += 1
    flush()
    return ordered


def _add_last_lines(pieces: list[Line], sides: dict[int, int]) -> None:
    """The last line of a paragraph across the columns may be too short to reach over them."""
    across = [p for p in pieces if sides[id(p)] == 0]
    for last in across:
        for p in pieces:
            if (
                sides[id(p)] == 1
                and abs(p.box.x0 - last.box.x0) < 1.5
                and abs(p.size - last.size) < 0.3
                and p.glyphs[0].font == last.glyphs[-1].font
                and 0.9 * p.size < p.base - last.base < 1.3 * p.size
                and not any(
                    o is not p and 0 <= o.base - last.base < 1.3 * p.size and o is not last
                    for o in pieces
                )
            ):
                sides[id(p)] = 0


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
