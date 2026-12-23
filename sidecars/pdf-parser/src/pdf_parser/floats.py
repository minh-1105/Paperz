"""Taking figures, tables, footnotes and display equations out of the text."""

import re
from dataclasses import dataclass, field, replace
from statistics import median
from typing import Literal

from .cells import Cell, algorithm_lines, table_cells
from .chars import BAD, SPACE, Box, Page
from .headings import ALGORITHM, NUMBERED, caption_label, heading
from .layout import CELL_GAP, Line, split_cells

# Some publishers' fonts call their `=`, `(` and `)` by other letters: `¼`, `ð`, `Þ`.
RELATION = re.compile(r"[=¼≤≥≈∼∝≡∈<>≜←→]")
PLAIN_WORD = re.compile(r"[A-Za-z]?[a-z]+[.,:;]?")
# At the end of a line: an equation's number may be joined to the equation.
LAST_NUMBER = re.compile(r"(?:^|\s)[(ð][A-Z]?\.?\d+(\.\d+)*[a-z]?[)Þ]$")
LIST_ITEM = re.compile(r"^[•▪◦‣]\s*[A-Za-z]{2}")
EQUATION_NUMBER = re.compile(r"^[(ð][A-Z]?\.?\d+(\.\d+)*[a-z]?[)Þ]$")


@dataclass(frozen=True, slots=True)
class Metrics:
    """Measurements of the paper's running text."""

    size: float
    leading: float


@dataclass(slots=True)
class Float:
    kind: Literal["figure", "table", "equation"]
    page: int
    caption: list[Line] = field(default_factory=list)
    picture: Box | None = None
    rows: list[list[str]] = field(default_factory=list)
    text: str = ""
    algorithm: bool = False
    """Pseudocode, shown as a picture."""
    cells: list[Cell] = field(default_factory=list)
    """The words of a table or an algorithm, by cell or by line."""


@dataclass(slots=True)
class Footnote:
    """Text beside the running text: footnotes, or what stands in the margin."""

    lines: list[Line]
    several: bool = False
    """The lines may be several paragraphs."""


Item = Line | Float | Footnote
Caption = tuple[Literal["figure", "table"], list[Line]]


def take_floats(page: Page, lines: list[Line], body: Metrics) -> list[Item]:
    """The page's lines with everything that is not running text replaced by one item."""
    beside = [line for line in lines if line.aside]
    lines = [line for line in lines if not line.aside]
    items: list[Item] = list(lines)
    graphics = _without_frames(page, lines, body)
    page = replace(page, graphics=graphics)
    captions = _captions(page, lines, body)
    caption_lines = [line for _, caption in captions for line in caption]
    regions: list[Box] = []
    for title, region in _algorithms(page, lines, body):
        regions.append(region)
        found = Float("figure", page.number, title, picture=region, algorithm=True)
        body_lines = [x for x in lines if x not in title and region.holds_center_of(x.box)]
        found.cells = algorithm_lines(page, region, body_lines)
        _replace(items, title, found)
    for kind, caption in captions:
        found = Float(kind, page.number, caption)
        others = [x for x in lines if x not in caption_lines and not _inside(x, regions)]
        if kind == "figure":
            region = _figure_box(page, caption, others, caption_lines, regions, body)
            found.picture = region
        else:
            # A table without rules may be a drawing (an included PDF): take its text.
            region = _table_box(page, caption, others, body) or _figure_box(
                page, caption, others, caption_lines, regions, body, below_first=True
            )
            if region:
                rows = [x for x in others if region.holds_center_of(x.box)]
                found.cells = table_cells(page, region, rows)
                found.rows = table_rows([cell for row in rows for cell in split_cells(row)])
        if region:
            regions.append(region)
        _replace(items, caption, found)
    for box in _drawings(page, lines, regions, body):  # Without a caption.
        known = any(region.holds_center_of(box) for region in regions)
        if min(box.width, box.height) > 50 and not known:
            regions.append(box)
            below = (i for i, item in enumerate(items) if _is_below(item, box))
            items.insert(next(below, len(items)), Float("figure", page.number, picture=box))
    items = [i for i in items if not (isinstance(i, Line) and _inside(i, regions))]
    _rejoin(items, body)
    _take_footnotes(page, items, body)
    _take_equations(page, items, body)
    beside = [line for line in beside if not _inside(line, regions)]
    if beside:
        items.append(Footnote(beside))
    return items


def _runs(lines: list[Line], body: Metrics) -> list[list[Line]]:
    """Consecutive lines of running text, close under each other."""
    runs: list[list[Line]] = []
    for line in lines:
        if not _is_prose(line, body):
            continue
        last = runs[-1][-1] if runs else None
        if (
            last is not None
            and last.column == line.column
            and 0 < line.base - last.base < 1.5 * body.leading
        ):
            runs[-1].append(line)
        else:
            runs.append([line])
    return runs


def _without_frames(page: Page, lines: list[Line], body: Metrics) -> list[Box]:
    """The page's drawings without those that only stand behind or around running text: a
    coloured box, a border. The lines in such a box get its width as their column."""
    captions = [line for line in lines if caption_label(line)]
    runs = [run for run in _runs(lines, body) if len(run) > 1]
    kept: list[Box] = []
    for box in page.graphics:
        inside = [run for run in runs if all(box.holds_center_of(x.box) for x in run)]
        if not inside:
            kept.append(box)
            continue
        # A captioned box of text (an example, a prompt) is a figure.
        near = any(
            _overlap(c.box, box.x0, box.x1)
            and min(abs(c.box.top - box.bottom), abs(box.top - c.box.bottom)) < 2.5 * body.leading
            for c in captions
        )
        holds_caption = any(box.holds_center_of(c.box) for c in captions)
        if near and not holds_caption and box.height < 0.6 * page.height:
            kept.append(box)
            continue
        left = min(x.box.x0 for run in inside for x in run)
        right = max(x.box.x1 for run in inside for x in run)
        for line in lines:
            if box.holds_center_of(line.box) and line.left <= left and line.right >= right:
                line.left, line.right = left, right
    return kept


def _drawings(page: Page, lines: list[Line], regions: list[Box], body: Metrics) -> list[Box]:
    """Pictures and drawings without a caption. A diagram is many small shapes (boxes and
    arrows): those close to each other are one drawing."""
    free = [g for g in page.graphics if not any(r.holds_center_of(g) for r in regions)]
    found = [g for g in free if min(g.width, g.height) > 50]
    prose = [line for run in _runs(lines, body) if len(run) > 1 for line in run]
    if len(free) <= 2000:
        shapes = [g for g in free if g not in found]
        reach = 1.5 * body.size
        groups: list[tuple[Box, int]] = []
        for shape in shapes:
            box, count = shape, int(min(shape.width, shape.height) > 10)
            joined = True
            while joined:
                joined = False
                for other in groups:
                    if _close(box, other[0], reach):
                        groups.remove(other)
                        box, count = box.union(other[0]), count + other[1]
                        joined = True
                        break
            groups.append((box, count))
        found += [
            box
            for box, count in groups
            if count >= 3
            and min(box.width, box.height) > 50
            and not any(box.holds_center_of(line.box) for line in prose)
        ]
    return found


def _close(a: Box, b: Box, reach: float) -> bool:
    return (
        max(a.x0, b.x0) - min(a.x1, b.x1) < reach
        and max(a.top, b.top) - min(a.bottom, b.bottom) < reach
    )


def _algorithms(page: Page, lines: list[Line], body: Metrics) -> list[tuple[list[Line], Box]]:
    """Each algorithm's title and area: from the rule over the title to the last one, as the
    LaTeX packages draw them. Without these rules it is left as text."""
    found: list[tuple[list[Line], Box]] = []
    for title in lines:
        if not ALGORITHM.match(title.text):
            continue
        rules = sorted(
            (r for r in page.rules if abs(r.x0 - title.box.x0) < 2 * body.size),
            key=lambda r: r.top,
        )
        over = [r for r in rules if 0 <= title.base - r.top < 2 * body.leading]
        if not over:
            continue
        top = over[-1]
        under = [
            r for r in rules if r.top > title.base and abs(r.width - top.width) < 0.05 * top.width
        ]
        if not under:
            continue
        # A long title is surely one if a rule follows it and another ends the algorithm.
        longest = 8 if len(under) > 1 else 1.5
        if under[0].top - title.base > longest * body.leading:
            continue
        whole = [
            x
            for x in lines
            if x is title or (x.column == title.column and title.base < x.base < under[0].top)
        ]
        end = under[1] if len(under) > 1 else under[0]
        region = top.union(end)
        if region.height > 2 * body.leading:
            found.append((whole, region))
    return found


def _replace(items: list[Item], lines: list[Line], replacement: Item) -> None:
    """Puts `replacement` where the first of `lines` is and removes them."""
    ids = {id(line) for line in lines}
    at = next(i for i, item in enumerate(items) if id(item) in ids)
    rest = [item for item in items[at:] if id(item) not in ids]
    items[:] = [*items[:at], replacement, *rest]


def _inside(line: Line, regions: list[Box]) -> bool:
    return any(region.holds_center_of(line.box) for region in regions)


def _overlap(box: Box, left: float, right: float) -> bool:
    return min(box.x1, right) - max(box.x0, left) > 0


def _is_below(item: Item, box: Box) -> bool:
    return (
        isinstance(item, Line) and item.box.top >= box.bottom and _overlap(item.box, box.x0, box.x1)
    )


def _is_prose(line: Line, body: Metrics) -> bool:
    """A line of running text, as opposed to a label or a table cell."""
    return (
        line.size > 0.85 * body.size
        and line.box.width > 0.6 * (line.right - line.left)
        and line.share("math") < 0.3
    )


def _rejoin(items: list[Item], body: Metrics) -> None:
    """Puts symbols set off their line, such as a root or a low script, back into the text."""
    lines = [item for item in items if isinstance(item, Line)]
    hosts = [x for x in lines if _is_prose(x, body) and not _is_display(x, body)]
    joined: set[int] = set()
    for piece in sorted(lines, key=lambda x: x.box.x0):
        if piece.box.width > 8 * body.size and piece.box.x0 < piece.left + 1.2 * body.size:
            continue
        base = piece.base
        near = [
            x
            for x in hosts
            if x is not piece
            and x.column == piece.column
            and abs(x.base - base) < 0.8 * x.size
            and x.box.x0 < piece.box.x1
            and piece.box.x0 < x.box.x1 + CELL_GAP * x.size
        ]
        if not near or piece in hosts:
            continue
        host = min(near, key=lambda x: abs(x.base - base))
        center = piece.box.x0 + min(piece.box.width, piece.size) / 2
        at = next(
            (i for i, c in enumerate(host.chars) if c is not SPACE and (c.x0 + c.x1) / 2 > center),
            len(host.chars),
        )
        if piece.size < 0.85 * host.size and at and host.chars[at - 1] is SPACE:
            at -= 1  # A script belongs to the letter before it.
        space = [SPACE] if at == len(host.chars) else []
        host.chars = [*host.chars[:at], *space, *piece.chars, *host.chars[at:]]
        host.refresh()
        joined.add(id(piece))
    items[:] = [item for item in items if id(item) not in joined]


def _at_margin(line: Line) -> bool:
    """Unlike a title inside a drawing."""
    return line.box.x0 < line.left + 2 or NUMBERED.match(line.text) is not None


def _captions(page: Page, lines: list[Line], body: Metrics) -> list[Caption]:
    def in_paragraph(index: int) -> bool:
        """A sentence about `Figure 1.` that was wrapped just before the word."""
        line, above = lines[index], lines[index - 1]
        return (
            index > 0
            and above.column == line.column
            and 0 < line.base - above.base < 1.3 * body.leading
            and abs(above.size - line.size) < 0.3
            and _is_prose(above, body)
            and not ruled_off(above, line)
        )

    def ruled_off(above: Line, line: Line) -> bool:
        return any(
            above.base < (r.top + r.bottom) / 2 < line.base and _overlap(line.box, r.x0, r.x1)
            for r in page.rules
        )

    def more(caption: list[Line], line: Line) -> bool:
        """Whether `line` can start another paragraph of a figure's caption: set like it, and
        unlike the text."""
        last = caption[-1]
        return (
            caption[0].text[:3].lower() == "fig"
            and abs(line.size - last.size) < 0.07 * last.size
            and line.size < 0.97 * body.size
            and line.glyphs[0].font == last.glyphs[0].font
            and abs(line.box.x0 - caption[0].box.x0) < 1.5
        )

    captions: list[Caption] = []
    index = 0
    while index < len(lines):
        match = caption_label(lines[index])
        if not match or in_paragraph(index):
            index += 1
            continue
        caption = [lines[index]]
        # A label alone on its line (`TABLE II`) is centred over a wider title.
        bare = match[1] >= len(lines[index].text.rstrip())
        for line in lines[index + 1 :]:
            last = caption[-1]
            start = caption[1] if bare and len(caption) > 1 else caption[0]
            # ...often in small capitals, which are smaller than the label.
            title = (
                bare
                and abs(_centre(line.box) - _centre(caption[0].box)) < 2 * caption[0].size
                and 0.7 * caption[0].size < line.size < 1.2 * caption[0].size
            )
            again = more(caption, line)
            if (
                line.column != last.column
                or not 0 < line.base - last.base < (2.2 if again else 1.45) * last.size
                or (abs(line.size - last.size) > 0.3 and not title and not again)
                or (line.box.x0 > last.box.x1 and not title)
                or (line.box.x0 < start.box.x0 - 2 * last.size and not title)
                or ruled_off(last, line)
                or caption_label(line)
            ):
                break
            caption.append(line)
        if bare and len(caption) == 1:  # A label with no title: not a caption.
            index += 1
            continue
        caption += _beside(caption, lines, body)
        captions.append(("table" if match[0].lower().startswith("tab") else "figure", caption))
        index += sum(line.column == caption[0].column for line in caption)
    return captions


def _beside(caption: list[Line], lines: list[Line], body: Metrics) -> list[Line]:
    """The rest of a caption set in two columns under a wide figure: lines in the next column
    that start level with the caption, in its small type."""
    first = caption[0]
    if first.size > 0.95 * body.size:
        return []
    found: list[Line] = []
    for line in lines:
        if line.column <= first.column or line.page != first.page:
            continue
        if not found:
            level = abs(line.base - first.base) < 1 and line.box.x0 < line.left + 2
            if level and abs(line.size - first.size) < 0.3 and not caption_label(line):
                found.append(line)
            continue
        last = found[-1]
        if (
            line.column != last.column
            or abs(line.size - last.size) > 0.3
            or not 0 < line.base - last.base < 1.45 * last.size
        ):
            break
        found.append(line)
    return found


def _figure_box(
    page: Page,
    caption: list[Line],
    lines: list[Line],
    captions: list[Line],
    taken: list[Box],
    body: Metrics,
    below_first: bool = False,
) -> Box | None:
    """The drawings between the caption and the text above it (or else below it). A table's
    caption is usually above it, so `below_first` looks below first."""
    top, bottom = caption[0].box.top, max(x.box.bottom for x in caption)
    left, right = min(x.left for x in caption), max(x.right for x in caption)
    near = [x for x in lines if _overlap(x.box, left, right)]
    walls = [x for x in near if _is_prose(x, body) or (_at_margin(x) and heading(x, body.size))]
    walls += [x for x in captions if x not in caption and _overlap(x.box, left, right)]
    above = max((w.box.bottom for w in walls if w.box.bottom <= top + 1), default=0)
    below = min((w.box.top for w in walls if w.box.top >= bottom - 1), default=page.height)
    sides = [(above, top), (bottom, below)]
    for low, high in reversed(sides) if below_first else sides:
        graphics = [
            g
            for g in page.graphics
            if low - 3 <= (g.top + g.bottom) / 2 <= high + 3
            and left - 5 <= (g.x0 + g.x1) / 2 <= right + 5
            and not any(box.holds_center_of(g) for box in taken)
        ]
        if not graphics:
            continue
        box = graphics[0]
        for g in graphics[1:]:
            box = box.union(g)
        for line in near:
            if low <= line.box.top and line.box.bottom <= high + 1:
                box = box.union(line.box)
        # A clipped drawing can report bounds far beyond what is visible. A table drawing
        # can be wider than its caption's column, so it is only kept on the page.
        x0, x1 = (0, page.width) if below_first else (left - 20, right + 20)
        return Box(
            max(box.x0, x0),
            max(box.top, low),
            min(box.x1, x1),
            min(box.bottom, high),
        )
    return None


def _table_box(page: Page, caption: list[Line], lines: list[Line], body: Metrics) -> Box | None:
    """The area between the first and the last rule next to the caption."""
    top, bottom = caption[0].box.top, max(x.box.bottom for x in caption)
    left, right = min(x.left for x in caption), max(x.right for x in caption)
    rules = [r for r in page.rules if left - 20 <= (r.x0 + r.x1) / 2 <= right + 20]
    rules.sort(key=lambda r: r.top)
    # Rows of a table are cut into cells, so a lone wide line at the margin is text.
    prose = [
        x
        for x in lines
        if _overlap(x.box, left, right)
        and _is_prose(x, body)
        and x.box.x0 <= x.left + 2
        and not any(o is not x and abs(o.base - x.base) < 0.3 * x.size for o in lines)
        and not _has_cells(x, lines)
    ]

    def chain(candidates: list[Box], edge: float) -> Box | None:
        box: Box | None = None
        for rule in candidates:
            low, high = sorted((edge, rule.top))
            if any(low < x.base < high for x in prose):
                break
            if box is None and high - low > 4 * body.leading:
                break
            if box is None:
                box = rule
            elif _overlap(rule, box.x0, box.x1):
                box = box.union(rule)
        return box if box and box.height > body.size else None

    under = chain([r for r in rules if r.top > bottom - 3], bottom)
    over = chain([r for r in reversed(rules) if r.top < top + 3], top)
    if under and over:
        if under.top - bottom <= top - over.bottom:
            over = None
        else:
            under = None
    box = under or over
    if box is None:
        return None
    # A header can stand between the caption and the first rule.
    low, high = (bottom, box.top) if under else (box.bottom, top)
    for line in lines:
        if low < line.base < high and _overlap(line.box, left, right):
            box = box.union(line.box)
    return box


def _has_cells(line: Line, lines: list[Line]) -> bool:
    """Whether a wide line is a row of a table whose cells nearly touch: another line starts
    where one of its cells does."""
    return any(
        abs(other.box.x0 - cell.box.x0) < 1.5
        for cell in split_cells(line)[1:]
        for other in lines
        if other is not line and other.box.x0 > line.box.x0 + 2 * line.size
    )


def _take_footnotes(page: Page, items: list[Item], body: Metrics) -> None:
    for column in sorted({i.column for i in items if isinstance(i, Line)}):
        lines = [i for i in items if isinstance(i, Line) and i.column == column]
        start = len(lines)
        while start > 0 and lines[start - 1].size < 0.95 * body.size:
            start -= 1
        notes = lines[start:]
        if not notes or notes[0].base < 0.4 * page.height:
            continue
        first = notes[0]
        marked = first.glyphs[0].size < 0.85 * first.size or first.text[0] in "*∗†‡§¶"
        ruled = any(
            0 <= first.base - rule.top < 2 * body.leading
            and rule.width < 0.6 * (first.right - first.left)
            and abs(rule.x0 - first.left) < 5
            for rule in page.rules
        )
        if marked or ruled:
            _replace(items, notes, Footnote(notes))


def _is_display(line: Line, body: Metrics) -> bool:
    """Whether the line looks like (a piece of) a display equation."""
    if EQUATION_NUMBER.match(line.text):
        return True
    if line.box.x0 < line.left + 1.2 * body.size or heading(line, body.size):
        return False
    # A list item that is mostly a formula.
    if LIST_ITEM.match(line.text):
        return False
    letters = [c for c in line.glyphs if c.text.isalpha() and not c.math]
    if line.share("math") >= 0.3 or not letters:
        return True
    words = line.text.split()
    plain = sum(PLAIN_WORD.fullmatch(word) is not None for word in words)
    centered = line.box.x1 < line.right - 1.2 * body.size
    return centered and RELATION.search(line.text) is not None and plain <= 0.25 * len(words)


def _numbered_rows(lines: list[Line], body: Metrics) -> set[int]:
    """The `id`s of the lines of equations known by the number at the right edge: everything
    on the number's line, and the pieces of fractions and sums just over and under it."""
    found: set[int] = set()
    for number in lines:
        if not LAST_NUMBER.search(number.text) or number.box.x1 < number.right - 3:
            continue
        column = [x for x in lines if x.column == number.column]
        row = [x for x in column if abs(x.base - number.base) < 0.7 * body.size]
        words = " ".join(x.text for x in row).split()
        plain = sum(re.fullmatch(r"[A-Za-z]?[a-z]{2,}[.,:;]?", word) is not None for word in words)
        starts = min(x.box.x0 for x in row)
        # A sentence that ends with `(3)` starts at the margin and is mostly words.
        if plain > 0.4 * len(words) or (starts < number.left + 2 and plain > 2):
            continue
        group = list(row)
        for x in sorted(column, key=lambda x: abs(x.base - number.base)):
            if x in group or abs(x.base - number.base) > 2.2 * body.size:
                continue
            narrow = x.box.width < 0.5 * (x.right - x.left) and x.box.x0 > x.left + body.size
            touches = any(
                min(x.box.x1, y.box.x1) > max(x.box.x0, y.box.x0) - body.size
                and max(x.box.top - y.box.bottom, y.box.top - x.box.bottom) < 0.3 * body.size
                for y in group
            )
            if narrow and touches and not re.search(r"[a-z]{3,} [a-z]{2,} [a-z]{2,}", x.text):
                group.append(x)
        # The other lines of an equation on several lines: no words, only signs.
        grown = True
        while grown:
            grown = False
            box = _bounds(group)
            for x in column:
                if x in group or max(x.box.top - box.bottom, box.top - x.box.bottom) > body.size:
                    continue
                signs = RELATION.search(x.text) or re.search(r"[+−]", x.text) or x.share("math") > 0
                if signs and not re.search(r"[A-Za-z]{3}", x.text) and x not in group:
                    group.append(x)
                    grown = True
        found.update(id(x) for x in group)
    return found


def _take_equations(page: Page, items: list[Item], body: Metrics) -> None:
    lines = [item for item in items if isinstance(item, Line)]
    rows = _numbered_rows(lines, body)
    prose = [
        x for x in lines if id(x) not in rows and _is_prose(x, body) and not _is_display(x, body)
    ]

    def part_of_text(piece: Line) -> bool:
        """Scripts and fractions set apart from the line of text they belong to."""
        return not EQUATION_NUMBER.match(piece.text) and any(
            x.column == piece.column and abs(x.base - piece.base) < 0.75 * x.size for x in prose
        )

    groups: list[list[Line]] = []
    for line in lines:
        if id(line) not in rows and (not _is_display(line, body) or part_of_text(line)):
            continue
        for group in groups:
            if group[0].column == line.column and any(
                max(line.box.top - x.box.bottom, x.box.top - line.box.bottom) < 0.9 * body.size
                for x in group
            ):
                group.append(line)
                break
        else:
            groups.append([line])

    for group in groups:
        if not any(
            id(line) in rows or line.share("math") > 0 or RELATION.search(line.text)
            for line in group
        ):
            continue
        box = _bounds(group)
        if box.width < 2 * body.size:
            continue
        inside = [
            x
            for x in lines
            if x in group
            or (x.column == group[0].column and x not in prose and box.holds_center_of(x.box))
        ]
        box = _bounds(inside)
        # The limits of a sum stand over and under it.
        limits = [
            x
            for x in lines
            if x not in inside
            and x not in prose
            and x.column == group[0].column
            and x.size < 0.9 * body.size
            and x.box.width < 4 * body.size
            and box.x0 < _centre(x.box) < box.x1
            and max(x.box.top - box.bottom, box.top - x.box.bottom) < 0.5 * body.size
        ]
        inside += limits
        box = _bounds(inside)
        # Tall symbols reach beyond their line, but not into the next text.
        others = [x.box for x in lines if x not in inside and x.column == group[0].column]
        above = max((o.bottom for o in others if o.bottom <= box.top + 2), default=0)
        below = min((o.top for o in others if o.top >= box.bottom - 2), default=page.height)
        pad = 0.7 * body.size
        picture = Box(
            box.x0 - 3, max(box.top - pad, above), box.x1 + 3, min(box.bottom + pad, below)
        )
        text = " ".join(line.text for line in inside)
        _replace(items, inside, Float("equation", page.number, picture=picture, text=text))


def _centre(box: Box) -> float:
    return (box.x0 + box.x1) / 2


def _bounds(lines: list[Line]) -> Box:
    box = lines[0].box
    for line in lines[1:]:
        box = box.union(line.box)
    for c in (c for line in lines for c in line.glyphs if c.tex):
        box = box.union(Box(c.x0, c.top, c.x1, c.bottom))
    return box


def table_rows(cells: list[Line]) -> list[list[str]]:
    """Sorts cells into rows by baseline and into columns by position."""
    # The large brackets of a matrix have no text.
    cells = [c for c in cells if c.text.strip(f"{BAD} ")]
    if not cells:
        return []
    size = median(c.size for c in cells)
    rows: list[list[Line]] = []
    for cell in sorted(cells, key=lambda c: c.base):
        if rows and cell.base - rows[-1][0].base < 0.6 * size:
            rows[-1].append(cell)
        else:
            rows.append([cell])
    # Columns come from the fullest rows: a spanning cell would join columns.
    most = max(len(row) for row in rows)
    full = [c for row in rows if len(row) >= 0.7 * most for c in row]
    columns: list[list[float]] = []
    for cell in sorted(full, key=lambda c: c.box.x0):
        if columns and cell.box.x0 < columns[-1][1] - 0.1 * size:
            columns[-1][1] = max(columns[-1][1], cell.box.x1)
        else:
            columns.append([cell.box.x0, cell.box.x1])
    table: list[list[str]] = []
    for row in rows:
        texts = [""] * len(columns)
        for cell in sorted(row, key=lambda c: c.box.x0):
            center = (cell.box.x0 + cell.box.x1) / 2
            distances = [max(x0 - center, center - x1, 0) for x0, x1 in columns]
            at = distances.index(min(distances))
            texts[at] = f"{texts[at]} {cell.text.replace(BAD, '')}".strip()
        table.append(texts)
    return table


def markdown(rows: list[list[str]]) -> str:
    if not rows:
        return ""
    lines = ["| " + " | ".join(cell.replace("|", "\\|") for cell in row) + " |" for row in rows]
    lines.insert(1, "|" + "---|" * len(rows[0]))
    return "\n".join(lines)
