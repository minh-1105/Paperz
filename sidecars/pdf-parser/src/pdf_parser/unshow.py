"""Taking text off a PDF page by editing its content stream.

PDFium can remove a text object and write the page's content again, but what it writes is
not the page it read: text in Type 3 fonts (most matplotlib figures) is dropped, and colours
in other colour spaces turn black. So PDFium only says where each text object is, and here
the operators that show the chosen ones are taken out; the rest of the stream stays.

PDFium makes one text object for every operator that shows text, and one form object for every
one that draws a form XObject (an included figure), in the same order, which is how the two are
matched. When their numbers differ, the page is left to the caller. A form is changed in a copy,
since other pages may draw it too. An operator that draws several cells of a table is cut at its
wide moves, and only the chosen cells go.

The bars of fractions and roots, and lines under words, are drawings. They go with the text they
belong to: every thin line that lies wholly inside the text's area.
"""

import ctypes
from dataclasses import dataclass, field
from typing import Any

import pypdfium2.raw as raw
from pypdf import PdfWriter
from pypdf.generic import (
    ArrayObject,
    ContentStream,
    DictionaryObject,
    FloatObject,
    NameObject,
    StreamObject,
)

from .chars import Box
from .figures import Matrix, apply, compose
from .runs import WIDE, Glyph, cut

SHOW = {b"Tj", b"TJ", b"'", b'"'}
# Operators after which the next text no longer starts where the last one ended.
MOVE = {b"Td", b"TD", b"Tm", b"T*", b"BT", b"ET"}
PAINT = {b"f", b"F", b"f*", b"S", b"s", b"B", b"B*", b"b", b"b*"}
PATH = {b"m", b"l", b"c", b"v", b"y", b"re", b"h", b"W", b"W*"}
# A thicker line is not the bar of a fraction (points).
BAR = 1.5


@dataclass(frozen=True, slots=True)
class Shown:
    """A text object as PDFium placed it."""

    a: float
    b: float
    x: float
    y: float
    size: float


@dataclass(slots=True)
class Drawing:
    """The text and the forms drawn directly on a page or in a form, in PDFium's order."""

    texts: list[Shown] = field(default_factory=list)
    remove: set[int] = field(default_factory=set)
    """Which of `texts` to take off."""
    split: dict[int, list[Glyph]] = field(default_factory=dict)
    """Those of `texts` that go beyond the chosen areas: only their parts inside `areas` go, if
    they can be cut. If not, `remove` decides."""
    areas: list[Box] = field(default_factory=list)
    """In PDF coordinates: `top` is the lower edge."""
    forms: list["Drawing"] = field(default_factory=list)
    bars_in: list[Box] = field(default_factory=list)
    """Areas (PDF coordinates, `top` the lower edge) whose thin lines go too."""
    place: Matrix = (1, 0, 0, 1, 0, 0)
    """From the coordinates of its objects to the page's."""

    def count(self) -> int:
        """How many text objects to take off, forms included."""
        chosen = self.remove | {i for i, own in self.split.items() if self.holds_any(own)}
        return len(chosen) + sum(form.count() for form in self.forms)

    def holds(self, part: list[Glyph]) -> bool:
        """Whether the middle of `part` is in one of the areas."""
        x = (part[0].x0 + part[-1].x1) / 2
        return any(a.x0 <= x <= a.x1 and a.top <= part[0].y <= a.bottom for a in self.areas)

    def holds_any(self, glyphs: list[Glyph]) -> bool:
        return any(self.holds([glyph]) for glyph in glyphs)


class _MismatchError(Exception):
    """The operators are not the objects PDFium found."""


def shown(obj: Any) -> Shown:
    """The place of the PDFium text object `obj`."""
    m = raw.FS_MATRIX()
    raw.FPDFPageObj_GetMatrix(obj, m)
    size = ctypes.c_float()
    raw.FPDFTextObj_GetFontSize(obj, size)
    return Shown(m.a, m.b, m.e, m.f, size.value)


def _parts(operands: Any, operator: bytes) -> list[Any]:
    """The strings and numbers an operator of `SHOW` shows."""
    if operator == b"TJ":
        return list(operands[0]) if operands else []
    return [operands[-1]] if operands else []


def _is_text(part: Any) -> bool:
    return isinstance(part, str | bytes)


def _shows(operands: Any, operator: bytes) -> bool:
    return operator in SHOW and any(_is_text(p) and len(p) > 0 for p in _parts(operands, operator))


def _lead(operands: Any, operator: bytes) -> float:
    """The move before the first string, in thousandths of the font size."""
    total = 0.0
    for part in _parts(operands, operator):
        if _is_text(part):
            if len(part) > 0:
                break
        else:
            total += float(part)
    return total


def _step(this: Shown, following: Shown, lead: float, next_lead: float) -> float | None:
    """The `TJ` number that moves from where `this` starts to where `following` does."""
    square = this.a**2 + this.b**2
    if square == 0 or this.size == 0:
        return None
    along = ((following.x - this.x) * this.a + (following.y - this.y) * this.b) / square
    # An object starts after its own lead, which `following` still makes itself.
    return -1000 * along / this.size + lead - next_lead * following.size / this.size


def unshow(writer: PdfWriter, number: int, drawing: Drawing) -> bool:
    """Takes the text `drawing` marks off page `number` (from 1) of `writer`.

    False, with the page unchanged, if the page's own operators do not match `drawing`."""
    page = writer.pages[number - 1]
    contents = page.get("/Contents")
    if contents is None:
        return drawing.count() == 0
    resources = _resources(page)
    try:
        data, changed = _edited(writer, contents.get_object(), resources, drawing)
    except _MismatchError:
        return False
    new = StreamObject()
    new.set_data(data)
    page[NameObject("/Contents")] = writer._add_object(new.flate_encode())
    page[NameObject("/Resources")] = changed
    return True


def _resources(page: Any) -> DictionaryObject:
    """The page's resources, which it may take from its parents."""
    node = page
    while node is not None:
        if "/Resources" in node:
            return node["/Resources"].get_object()
        parent = node.get("/Parent")
        node = parent.get_object() if parent is not None else None
    return DictionaryObject()


def _edited(
    writer: PdfWriter, contents: Any, resources: DictionaryObject, drawing: Drawing
) -> tuple[bytes, DictionaryObject]:
    """The content of `contents` without the text `drawing` marks, and its resources."""
    stream = ContentStream(contents, writer, "bytes")
    operations: list[tuple[Any, bytes]] = stream.operations
    if drawing.remove or drawing.split:
        operations = _without_text(operations, drawing)
    if drawing.bars_in:
        operations = _without_bars(operations, drawing.bars_in, _start(contents, drawing.place))
    if any(form.count() for form in drawing.forms):
        operations, resources = _with_forms(writer, operations, resources, drawing.forms)
    stream.operations = operations
    return stream.get_data(), resources


def _with_forms(
    writer: PdfWriter,
    operations: list[tuple[Any, bytes]],
    resources: DictionaryObject,
    forms: list[Drawing],
) -> tuple[list[tuple[Any, bytes]], DictionaryObject]:
    """`operations` drawing copies of the forms that lose text, and the resources with the
    copies."""
    entry = resources.get("/XObject")
    objects: DictionaryObject = entry.get_object() if entry is not None else DictionaryObject()

    def form_of(operands: Any, op: bytes) -> Any | None:
        found = objects.get(operands[0]) if op == b"Do" and operands else None
        found = found.get_object() if found is not None else None
        return found if found is not None and found.get("/Subtype") == "/Form" else None

    drawn = [i for i, (operands, op) in enumerate(operations) if form_of(operands, op) is not None]
    if len(drawn) != len(forms):
        raise _MismatchError
    out = list(operations)
    copies = DictionaryObject(objects)
    for index, drawing in zip(drawn, forms, strict=True):
        if drawing.count() == 0:
            continue
        form = form_of(*operations[index])
        assert form is not None  # `drawn` holds only forms.
        own = form.get("/Resources")
        data, changed = _edited(
            writer, form, own.get_object() if own is not None else resources, drawing
        )
        copy = StreamObject()
        for key, value in form.items():
            if key not in ("/Length", "/Filter", "/DecodeParms"):
                copy[NameObject(key)] = value
        copy[NameObject("/Resources")] = changed
        copy.set_data(data)
        name = NameObject(f"/PzForm{len(copies)}")
        copies[name] = writer._add_object(copy.flate_encode())
        out[index] = ([name], b"Do")
    resources = DictionaryObject(resources)
    resources[NameObject("/XObject")] = copies
    return out, resources


def _without_text(operations: list[tuple[Any, bytes]], drawing: Drawing) -> list[tuple[Any, bytes]]:
    """`operations` without those that show the text `drawing` marks."""
    objects = drawing.texts
    shows = [i for i, (operands, op) in enumerate(operations) if _shows(operands, op)]
    if len(shows) != len(objects):
        raise _MismatchError
    at = {index: i for i, index in enumerate(shows)}
    out: list[tuple[Any, bytes]] = []
    for index, (operands, op) in enumerate(operations):
        i = at.get(index)
        if i is not None and i in drawing.split and op == b"TJ":
            runs_on = i + 1 < len(shows) and _runs_on(operations, index, shows[i + 1])
            following = (objects[i + 1], _lead(*operations[shows[i + 1]])) if runs_on else None
            parts = _parts_kept(operands[0], objects[i], drawing, drawing.split[i], following)
            if parts is not None:
                out.append(([ArrayObject(parts)], op))
                continue
        if i is None or i not in drawing.remove:
            out.append((operands, op))
            continue
        # What `'` and `"` do besides showing text.
        if op == b'"':
            out.append(([operands[0]], b"Tw"))
            out.append(([operands[1]], b"Tc"))
        if op in (b"'", b'"'):
            out.append(([], b"T*"))
        if i + 1 == len(shows) or not _runs_on(operations, index, shows[i + 1]):
            continue
        following = operations[shows[i + 1]]
        step = _step(objects[i], objects[i + 1], _lead(operands, op), _lead(*following))
        if step:
            out.append(([ArrayObject([FloatObject(round(step, 3))])], b"TJ"))
    return out


def _parts_kept(
    parts: list[Any],
    this: Shown,
    drawing: Drawing,
    glyphs: list[Glyph],
    following: tuple[Shown, float] | None,
) -> list[Any] | None:
    """The operand of a `TJ` without its parts in the chosen areas, each replaced by a move of
    its length; `None` if it cannot be cut. `following` is the text object that starts where
    this one ends, if there is one, and its own lead."""
    runs: list[list[Any]] = [[]]
    for part in parts:
        if not _is_text(part) and float(part) < -1000 * WIDE and any(map(_is_text, runs[-1])):
            runs[-1].append(part)
            runs.append([])
        else:
            runs[-1].append(part)
    if not any(map(_is_text, runs[-1])) and len(runs) > 1:
        runs[-2] += runs.pop()
    found = cut(glyphs, len(runs) - 1) if len(runs) > 1 else None
    if found is None:
        return None
    out: list[Any] = []
    for n, (run, own) in enumerate(zip(runs, found, strict=True)):
        if not drawing.holds(own):
            out += run
            continue
        start = Shown(this.a, this.b, own[0].x, own[0].y, this.size)
        step = None
        if n + 1 < len(runs):
            after = found[n + 1][0]
            end = Shown(this.a, this.b, after.x, after.y, this.size)
            step = _step(start, end, 0, 0)
        elif following is not None:
            step = _step(start, following[0], 0, following[1])
        if n == 0:
            out += [FloatObject(_lead([ArrayObject(run)], b"TJ"))]
        if step:
            out.append(FloatObject(round(step, 3)))
    return out


def _start(contents: Any, place: Matrix) -> Matrix:
    """The matrix the operators of `contents` start with: PDFium's objects of a form already
    have the form's own."""
    own = contents.get("/Matrix") if isinstance(contents, DictionaryObject) else None
    if own is None or len(own) != 6:
        return place
    a, b, c, d, e, f = (float(v) for v in own)
    return compose((a, b, c, d, e, f), place)


def _without_bars(
    operations: list[tuple[Any, bytes]], areas: list[Box], place: Matrix
) -> list[tuple[Any, bytes]]:
    """`operations`, which start with the matrix `place`, without the thin horizontal lines
    inside `areas`."""
    out: list[tuple[Any, bytes]] = []
    saved: list[Matrix] = []
    points: list[tuple[float, float]] = []
    clips = False
    for operands, op in operations:
        if op == b"q":
            saved.append(place)
        elif op == b"Q":
            place = saved.pop() if saved else place
        elif op == b"cm" and len(operands) == 6:
            a, b, c, d, e, f = (float(x) for x in operands)
            place = compose((a, b, c, d, e, f), place)
        elif op == b"re" and len(operands) == 4:
            x, y, width, height = (float(v) for v in operands)
            points += [apply(place, x, y), apply(place, x + width, y + height)]
        elif op in PATH:
            clips = clips or op in (b"W", b"W*")
            values = [float(v) for v in operands]
            points += [apply(place, *pair) for pair in zip(values[::2], values[1::2], strict=False)]
        elif op in PAINT:
            if points and not clips and _is_bar(points, areas):
                operands, op = [], b"n"
            points, clips = [], False
        elif op == b"n":
            points, clips = [], False
        out.append((operands, op))
    return out


def _is_bar(points: list[tuple[float, float]], areas: list[Box]) -> bool:
    x0, x1 = min(x for x, _ in points), max(x for x, _ in points)
    y0, y1 = min(y for _, y in points), max(y for _, y in points)
    return (
        y1 - y0 < BAR
        and x1 - x0 > 2
        and any(a.x0 <= x0 and x1 <= a.x1 and a.top <= y0 and y1 <= a.bottom for a in areas)
    )


def _runs_on(operations: list[tuple[Any, bytes]], index: int, following: int) -> bool:
    """Whether the text at `following` starts where the one at `index` ends."""
    if operations[following][1] in (b"'", b'"'):
        return False
    return not any(op in MOVE for _, op in operations[index + 1 : following])
