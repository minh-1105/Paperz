"""Fractions and roots within a line of text.

On the page a fraction is a thin bar with characters over and under it, set off the line they
belong to, so reading line by line tears it apart. Here each one becomes a single character of
its line, which knows its LaTeX (`Char.tex`). Display equations are left alone: they are kept
as pictures.
"""

import re
from dataclasses import replace
from statistics import median

from .chars import SPACE, Box, Char, Page
from .inline import latex
from .layout import CELL_GAP, Line
from .symbols import hangs

# A thicker line is a drawing.
BAR = 1.5
# The bar of a fraction stands this high over the baseline, in font sizes (TeX's math axis).
AXIS = 0.25
# On a page with more thin lines (a chart), most are not fractions; looking at all is slow.
MAX_BARS = 600
ACCENTS = {
    "¯": ("bar", "\u0304"),
    "ˉ": ("bar", "\u0304"),
    "˜": ("tilde", "\u0303"),
    "ˆ": ("hat", "\u0302"),
    "˙": ("dot", "\u0307"),
    "ˇ": ("check", "\u030c"),
}
BULLETS = "•▪◦‣"
WORD = re.compile(r"(?<![^\W\d_])[A-Za-z]?[a-z]+(?![^\W\d_])")
FUNCTIONS = {
    "arg", "cos", "det", "diag", "dim", "exp", "gcd", "inf", "lim", "ln", "log", "max", "min",
    "mod", "sigmoid", "sign", "sin", "softmax", "sup", "tan", "tanh",
}  # fmt: skip


def join_formulas(page: Page, pieces: list[Line]) -> list[Line]:
    """`pieces` with each fraction and root in running text as one character. The bars used
    are taken out of `page`."""
    pieces = [_with_accents(piece) for piece in pieces]
    bars = [b for b in page.rules + page.graphics if b.height < BAR and b.width >= 2]
    bars = [b for b in bars if b.width < 0.4 * page.width]
    if not bars or len(bars) > MAX_BARS:
        return pieces
    glyphs = [c for piece in pieces for c in piece.glyphs]
    parts: dict[int, tuple[list[Char], Box]] = {}
    """For each character made: what it is made of, and its bar."""
    for bar in sorted(bars, key=lambda b: b.width):
        found = _root(bar, glyphs) or _fraction(bar, glyphs)
        if found is None:
            continue
        made, used = found
        ids = {id(c) for c in used}
        glyphs = [c for c in glyphs if id(c) not in ids]
        glyphs.append(made)
        parts[id(made)] = (used, bar)

    taken: set[int] = set()
    gone: set[int] = set()
    out: list[Line] = []

    def take(made: Char) -> None:
        used, bar = parts[id(made)]
        gone.add(id(bar))
        for char in used:
            if id(char) in parts:
                take(char)
            else:
                taken.add(id(char))

    for made in glyphs:
        if id(made) in parts and _in_text(made, glyphs, pieces):
            take(made)
            out.append(Line([made], page.number))
            script = _exponent(made, glyphs)
            if script is not None:
                power, used = script
                taken.update(id(c) for c in used)
                out.append(Line([power], page.number))
    if not out:
        return pieces
    page.rules = [b for b in page.rules if id(b) not in gone]
    page.graphics = [b for b in page.graphics if id(b) not in gone]
    for piece in pieces:
        out += _without(piece, taken)
    return out


def _with_accents(piece: Line) -> Line:
    """`piece` with each symbol and the accent over it as one character."""
    if not any(c.text in ACCENTS for c in piece.glyphs):
        return piece
    glyphs = piece.glyphs
    letters: dict[int, Char] = {}
    gone: set[int] = set()
    for i, accent in enumerate(glyphs):
        if accent.text not in ACCENTS:
            continue
        beside = [
            c
            for c in (*glyphs[max(i - 1, 0) : i], *glyphs[i + 1 : i + 2])
            if c.math
            and not c.tex
            and c.text.isalpha()
            and id(c) not in letters
            and abs(c.size - accent.size) < 0.2 * c.size
            and c.x0 - 0.1 * c.size < _middle(accent) < c.x1 + 0.15 * c.size
        ]
        if not beside:
            continue
        letter = min(beside, key=lambda c: abs(_middle(c) - _middle(accent)))
        command, mark = ACCENTS[accent.text]
        tex = f"\\{command}{{{_latex(Line([letter], piece.page))}}}"
        letters[id(letter)] = replace(letter, text=letter.text + mark, tex=tex)
        gone.add(id(accent))
    if not gone:
        return piece
    chars = [letters.get(id(c), c) for c in piece.chars if id(c) not in gone]
    return Line(chars, piece.page)


def _without(piece: Line, taken: set[int]) -> list[Line]:
    """`piece` without the characters in `taken`, cut where they were."""
    if not any(id(c) in taken for c in piece.chars):
        return [piece]
    runs: list[list[Char]] = [[]]
    for char in piece.chars:
        if id(char) in taken:
            runs.append([])
        elif runs[-1] or char is not SPACE:
            runs[-1].append(char)
    return [Line(run, piece.page) for run in runs if run]


def _middle(char: Char) -> float:
    return (char.x0 + char.x1) / 2


def _root(bar: Box, glyphs: list[Char]) -> tuple[Char, list[Char]] | None:
    sign = next(
        (
            c
            for c in glyphs
            if c.text == "√"
            and not c.tex
            and abs(bar.x0 - c.x1) < 0.25 * c.size
            and abs(bar.top - c.top) < 0.25 * c.size
        ),
        None,
    )
    if sign is None:
        return None
    inside = [
        c
        for c in glyphs
        if c is not sign
        and bar.x0 - 0.5 <= _middle(c) <= bar.x1 + 0.5
        and bar.top + 0.2 * c.size < c.base < sign.bottom + 0.3 * sign.size
    ]
    if not inside:
        return None
    line = _line(inside)
    text = line.text if len(inside) == 1 else f"({line.text})"
    made = _made(f"√{text}", f"\\sqrt{{{_latex(line)}}}", [sign, *inside], bar)
    return replace(made, base=line.base, size=line.size), [sign, *inside]


def _fraction(bar: Box, glyphs: list[Char]) -> tuple[Char, list[Char]] | None:
    y = bar.top
    near = [
        c for c in glyphs if bar.x0 - 1 <= _middle(c) <= bar.x1 + 1 and abs(c.base - y) < 2 * c.size
    ]
    over = _row([c for c in near if -0.1 * c.size < y - c.base < 0.9 * c.size], near, -1)
    under = _row([c for c in near if 0.4 * c.size < c.base - y < 1.4 * c.size], near, 1)
    if not over or not under or any(c in under for c in over):
        return None
    widths: list[float] = []
    for row in (over, under):
        left, right = min(c.x0 for c in row), max(c.x1 for c in row)
        if left < bar.x0 - 1.5 or right > bar.x1 + 1.5:
            return None
        widths.append(right - left)
        # A line under some words of a text: the text goes on beside it.
        base, size = row[0].base, row[0].size
        for c in glyphs:
            if (
                abs(c.base - base) < 0.1 * size
                and abs(c.size - size) < 0.1 * size
                and c not in row
                and (0 <= left - c.x1 < 0.6 * size or 0 <= c.x0 - right < 0.6 * size)
            ):
                return None
    # A narrow digit does not fill the width TeX gives it.
    if max(widths) + 0.15 * over[0].size < 0.65 * bar.width:
        return None
    top, bottom = _line(over), _line(under)
    texts = [x.text if len(x.glyphs) == 1 else f"({x.text})" for x in (top, bottom)]
    tex = f"\\frac{{{_latex(top)}}}{{{_latex(bottom)}}}"
    made = _made("/".join(texts), tex, over + under, bar)
    host = min(
        (
            c
            for c in glyphs
            if abs(c.base - y - AXIS * c.size) < 0.12 * c.size
            and not hangs(c.text, c.font)
            and c not in over
            and c not in under
            and max(c.x0 - bar.x1, bar.x0 - c.x1) < CELL_GAP * c.size
        ),
        key=lambda c: max(c.x0 - bar.x1, bar.x0 - c.x1),
        default=None,
    )
    size = host.size if host else top.size
    return replace(made, base=host.base if host else y + AXIS * size, size=size), over + under


def _exponent(made: Char, glyphs: list[Char]) -> tuple[Char, list[Char]] | None:
    """The exponent of `made`, or of the bracket after it, if there is one: set too high to be
    found as a script of its line."""
    size = made.size
    end = made.x1
    bracket = next(
        (
            c
            for c in glyphs
            if c.text in ")]|"
            and -0.1 * size < c.x0 - end < 0.4 * size
            and abs(c.base - made.base) < 0.2 * size
        ),
        None,
    )
    if bracket is not None:
        end = bracket.x1
    raised = sorted(
        (
            c
            for c in glyphs
            if not c.tex
            and c.size < 0.85 * size
            and 0.25 * size < made.base - c.base < 1.2 * size
            and c.x0 > end - 0.1 * size
        ),
        key=lambda c: c.x0,
    )
    run: list[Char] = []
    for char in raised:
        if char.x0 - end > 0.35 * size:
            break
        run.append(char)
        end = max(end, char.x1)
    if not run:
        return None
    line = _line(run)
    power = _made(f"^({line.text})", f"^{{{_latex(line)}}}", run, _around(run))
    return replace(power, base=made.base, size=size), run


def _around(chars: list[Char]) -> Box:
    return Box(
        min(c.x0 for c in chars),
        min(c.top for c in chars),
        max(c.x1 for c in chars),
        max(c.bottom for c in chars),
    )


def _row(closest: list[Char], near: list[Char], way: int) -> list[Char]:
    """The characters of the numerator (`way` -1) or the denominator (1), one of the largest
    first: the row of those `closest` to the bar, with its scripts, which may be further."""
    if not closest:
        return []
    first = min(closest, key=lambda c: way * c.base)
    row = [c for c in closest if abs(c.base - first.base) < 0.75 * first.size]
    main = max(row, key=lambda c: (c.size, -way * c.base))
    row = [c for c in near if abs(c.base - main.base) < 0.55 * main.size and c.size <= main.size]
    return [main, *(c for c in row if c is not main)]


def _line(chars: list[Char]) -> Line:
    ordered = sorted(chars, key=lambda c: c.x0)
    out = [ordered[0]]
    for a, b in zip(ordered, ordered[1:], strict=False):
        if b.x0 - a.x1 > 0.22 * max(a.size, b.size):
            out.append(SPACE)
        out.append(b)
    line = Line(out, 0)
    # A long script (`N_tokens`) must not pass for the line.
    line.size = max(c.size for c in ordered)
    line.base = median(c.base for c in ordered if c.size > 0.95 * line.size)
    return line


def _latex(line: Line) -> str:
    return latex([(c, line) for c in line.chars])


def _made(text: str, tex: str, used: list[Char], bar: Box) -> Char:
    return Char(
        text=text,
        x0=min(bar.x0, *(c.x0 for c in used)),
        x1=max(bar.x1, *(c.x1 for c in used)),
        base=0,
        size=0,
        font="",
        color=used[0].color,
        top=min(bar.top, *(c.top for c in used)),
        bottom=max(bar.bottom, *(c.bottom for c in used)),
        tex=tex,
    )


def _in_text(made: Char, glyphs: list[Char], pieces: list[Line]) -> bool:
    """Whether the line `made` belongs to is running text, not a display equation."""
    # Scripts too: a long one leaves a gap in the line under it.
    level = sorted(
        (c for c in glyphs if abs(c.base - made.base) < 0.8 * made.size), key=lambda c: c.x0
    )
    at = next(i for i, c in enumerate(level) if c is made)
    start = end = at
    while start > 0 and level[start].x0 - level[start - 1].x1 < CELL_GAP * made.size:
        start -= 1
    while end + 1 < len(level) and level[end + 1].x0 - level[end].x1 < CELL_GAP * made.size:
        end += 1
    row = [
        c
        for c in level[start : end + 1]
        if c is made or (abs(c.base - made.base) < 0.15 * made.size and c.size > 0.8 * made.size)
    ]
    if len(row) == 1:
        return False
    plain = [c for c in row if not c.math]
    words = _words(_line(plain).text) if plain else 0
    if words >= 3 or (plain and plain[0].text in BULLETS):
        return True
    # A paragraph's short last line starts where the lines above it do.
    return words > 0 and any(
        abs(p.box.x0 - row[0].x0) < 1.5
        and 0 < abs(p.base - made.base) < 2.4 * made.size
        and abs(p.size - made.size) < 0.1 * made.size
        and _words(p.text) >= 4
        for p in pieces
    )


def _words(text: str) -> int:
    return sum(len(w) > 1 and w not in FUNCTIONS for w in WORD.findall(text))


def leading(lines: list[Line]) -> float:
    """How much further apart than others the lines may be: a fraction pushes them away."""
    heights = [c.bottom - c.top for line in lines for c in line.glyphs if c.tex]
    size = median(line.size for line in lines)
    return max([1.0, *(h / size for h in heights)])
