"""Author names from the lines between the title and the abstract.

Like `crates/core/src/latex/names.rs`: no author is better than one who does not exist.
"""

import re

from .chars import SPACE
from .layout import Line, split_cells

NOT_IN_NAMES = re.compile(
    r"\b(universit\w*|institut\w*|college|school|department|dept|faculty|laborator\w*|labs?"
    r"|cent(?:er|re)|academy|research|corporation|company|inc|ltd|team|group|member|fellow"
    r"|google|microsoft|meta|facebook|amazon|deepmind|openai|nvidia)\b",
    re.IGNORECASE,
)
PARTICLES = frozenset(
    ["van", "von", "der", "den", "de", "del", "della", "di", "da", "dos", "du", "la", "le"]
    + ["ten", "ter", "bin", "ibn", "al", "el", "y", "e", "zu"]
)
MARKS = re.compile(r"[*∗†‡§¶♠♣♦♥♢♡⋆★✉]+")


def looks_like_name(text: str) -> bool:
    words = text.split()
    return (
        2 <= len(words) <= 6
        and not re.search(r"[\d@/:]", text)
        and not NOT_IN_NAMES.search(text)
        and all(word in PARTICLES or not word[0].islower() for word in words)
    )


def _split(line: Line) -> tuple[list[str], bool]:
    """The pieces of `line` without footnote marks, and whether the list goes on after it."""
    text = "".join(
        c.text for c in line.chars if c is SPACE or (c.size > 0.85 * line.size and not c.math)
    )
    text = MARKS.sub("", text)
    pieces = [p.strip() for p in re.split(r",|;|&|·|\band\b", text)]
    return [p for p in pieces if p], bool(re.search(r"(,|\band)\s*$", text))


def names_in(lines: list[Line]) -> list[str]:
    """The names of the first rows; affiliations and e-mail addresses follow them.

    Later rows count only if the list before was not finished, or if names are set in
    bold and the row is too.
    """
    names: list[str] = []
    bold = False
    unfinished = False
    base = 0.0
    for line in (cell for row in lines for cell in split_cells(row)):
        pieces, goes_on = _split(line)
        if not pieces or not all(looks_like_name(p) for p in pieces):
            unfinished = False
            continue
        same_row = bool(names) and abs(line.base - base) < 0.5 * line.size
        if not names:
            bold = line.share("bold") > 0.6
        elif not (same_row or unfinished or (bold and line.share("bold") > 0.6)):
            continue
        names += pieces
        unfinished = goes_on
        base = line.base
    return names
