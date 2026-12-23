"""From lines to running text with placeholders (architecture.md, section 4)."""

import re
from collections import Counter
from collections.abc import Iterable
from itertools import groupby

from .chars import BAD, SPACE, Char
from .layout import Line
from .schema import Placeholder, PlaceholderKind
from .symbols import BLACKBOARD_FONT, SYMBOL_FONT

URL = re.compile(r"(?:https?://|www\.)[^\s<>⟦⟧]*[^\s<>⟦⟧.,;:!?)\]}'\"”’]")
CITATION = re.compile(r"\[(\d{1,3}(?:\s*[,;–-]\s*\d{1,3})*)\]")
WORD = re.compile(r"[^\W\d_]+(?:-[^\W\d_]+)*")
OPERATORS = set("=+-−±×·∗*/<>≤≥≪≫≈∼≡≠∈∉⊂⊆∪∩→←↔⇒|∥∘⊙⊗⊕")
NEUTRAL = set("0123456789()[]{}.,;:!'′") | OPERATORS
PREFIX: dict[PlaceholderKind, str] = {
    "math_inline": "M",
    "citation": "C",
    "ref": "R",
    "url": "U",
    "code_inline": "K",
    "format": "F",
}


class Vocabulary:
    """The words of the paper, to tell `self-attention` from `atten-tion` at a line end."""

    def __init__(self, lines: Iterable[Line]) -> None:
        self.words = Counter[str]()
        cut = False
        for line in lines:
            # The last word may be cut, and then the next line starts with its other half.
            words = WORD.findall(line.text)[int(cut) : -1]
            cut = line.text.endswith("-")
            for word in words:
                self.words[word.lower()] += 1
                if "-" in word:
                    self.words.update(word.lower().split("-"))

    def keeps_hyphen(self, start: str, end: str) -> bool:
        """Whether `start-` + `end` is a compound rather than a word cut in two."""
        capitals = len(end) > 1 and end.isupper() and start.isupper()
        if not (end[:1].islower() or capitals) or not start[-1:].isalpha():
            return True
        start, end = start.lower(), end.lower()
        compound, joined = self.words[f"{start}-{end}"], self.words[start + end]
        if compound or joined:
            return compound > joined
        return len(start) > 2 and len(end) > 2 and bool(self.words[start] and self.words[end])


class Inline:
    """Renders lines as text, allocating placeholders for the whole document."""

    def __init__(self, vocabulary: Vocabulary, citation_keys: set[str]) -> None:
        self.vocabulary = vocabulary
        self.citation_keys = citation_keys
        self.placeholders: dict[str, Placeholder] = {}
        self.counts = Counter[PlaceholderKind]()

    def token(self, kind: PlaceholderKind, value: str) -> str:
        self.counts[kind] += 1
        key = f"{PREFIX[kind]}{self.counts[kind]}"
        self.placeholders[key] = Placeholder(kind=kind, value=value)
        return f"⟦{key}⟧"

    def plain(self, lines: list[Line]) -> str:
        """The text without placeholders: titles, references."""
        return _tidy("".join(c.text for c, _ in self._join(lines)))

    def text(self, lines: list[Line]) -> str:
        """The text with math, citations and URLs as placeholders."""
        chars = self._join(lines)
        out: list[str] = []
        position = 0
        for start, end in math_spans(chars):
            out.append("".join(c.text for c, _ in chars[position:start]))
            out.append(self.token("math_inline", latex(chars[start:end])))
            position = end
        out.append("".join(c.text for c, _ in chars[position:]))
        text = "".join(out)
        text = URL.sub(lambda m: self.token("url", m[0]), text)
        text = CITATION.sub(self._citation, text)
        return _tidy(text)

    def _citation(self, match: re.Match[str]) -> str:
        keys: list[str] = []
        for part in re.split(r"\s*[,;]\s*", match[1]):
            ends = [int(n) for n in re.split(r"\s*[–-]\s*", part)]
            keys += [str(n) for n in range(ends[0], ends[-1] + 1)]
        if not keys or not set(keys) <= self.citation_keys:
            return match[0]
        return self.token("citation", f"\\cite{{{','.join(keys)}}}")

    def _join(self, lines: list[Line]) -> list[tuple[Char, Line]]:
        """The characters of all lines, with words cut at line ends joined again."""
        out: list[tuple[Char, Line]] = []
        for line in lines:
            if out:
                before = re.search(r"(\S+)-$", "".join(c.text for c, _ in out[-60:]))
                after = WORD.match(line.text)
                if before is None:
                    out.append((SPACE, line))
                else:
                    start = re.split(r"[^\w]", before[1])[-1]
                    end = after[0].split("-")[0] if after else ""
                    if not self.vocabulary.keeps_hyphen(start, end):
                        out.pop()
            out.extend((c, line) for c in line.chars)
        return out


def _tidy(text: str) -> str:
    text = re.sub(r"\s+", " ", text)
    return re.sub(r" ([,.;:)\]])", r"\1", text).strip()


def _script(char: Char, line: Line) -> int:
    """1 for a superscript, -1 for a subscript, 0 for a character on the line."""
    if char.size >= 0.85 * line.size:
        return 0
    rise = (line.base - char.base) / line.size
    return 1 if rise > 0.15 else -1 if rise < -0.05 else 0


def math_spans(chars: list[tuple[Char, Line]]) -> list[tuple[int, int]]:
    """The inline formulas, as index ranges."""
    strong = [
        c is not SPACE
        and (
            (c.math and c.text not in ".,;:•·§†‡¶()[]")
            or (_script(c, line) != 0 and c.text not in ".,")
        )
        for c, line in chars
    ]
    spans: list[tuple[int, int]] = []
    i = 0
    while i < len(chars):
        if not strong[i]:
            i += 1
            continue
        start = end = i
        depth = 0
        j = i
        while j < len(chars):
            char = chars[j][0]
            if not strong[j] and char is not SPACE and char.text not in NEUTRAL:
                break
            if char.text in "([":
                depth += 1
            elif char.text in ")]":
                if depth == 0 and not strong[j]:
                    break
                depth = max(0, depth - 1)
                if depth == 0:
                    end = j
            elif char.text in ",.;:" and depth == 0 and not strong[j]:
                # Inside a number, or the end of the formula.
                following = chars[j + 1][0].text if j + 1 < len(chars) else " "
                if not (char.text in ".," and following.isdigit()):
                    break
            elif strong[j] or (char.text.isdigit() and _continues(chars, end, j)):
                end = j
            j += 1
        # A factor or an opening bracket set directly before: `2n`.
        while (
            start > 0 and chars[start - 1][0].text.isdigit() and (not spans or spans[-1][1] < start)
        ):
            start -= 1
        spans.append((start, end + 1))
        i = end + 1
    return spans


def _continues(chars: list[tuple[Char, Line]], end: int, j: int) -> bool:
    """Whether the digit at `j` belongs to the formula ending at `end`: `n = 512`."""
    between = [c.text for c, _ in chars[end + 1 : j] if c is not SPACE]
    if not between:
        return j == end + 1
    return any(t in OPERATORS for t in between) or all(t.isdigit() or t in ".," for t in between)


LATEX_ESCAPES = {
    "\\": r"\backslash ",
    "{": r"\{",
    "}": r"\}",
    "%": r"\%",
    "#": r"\#",
    "&": r"\&",
    "$": r"\$",
    "_": r"\_",
    "^": r"\hat{}",
    "~": r"\sim ",
    "√": r"\surd ",
    "∑": r"\sum ",
    "∏": r"\prod ",
    "∫": r"\int ",
    "⋃": r"\bigcup ",
    "⋂": r"\bigcap ",
    "⨀": r"\bigodot ",
    "⨁": r"\bigoplus ",
    "⨂": r"\bigotimes ",
    BAD: r"\square ",
}


def latex(chars: list[tuple[Char, Line]]) -> str:
    """LaTeX for an inline formula: its symbols, with scripts. KaTeX reads Unicode symbols."""
    out: list[str] = []
    # The scripts since the last base: TeX takes one of each kind.
    scripts: dict[str, str] = {}

    def flush() -> None:
        out.extend(f"{sign}{{{body}}}" for sign, body in scripts.items())
        scripts.clear()

    for script, items in groupby(chars, key=lambda item: _level(item)):
        group = [c for c, _ in items]
        body = ""
        for roman, letters in groupby(group, key=lambda c: c.text.isalpha() and not c.math):
            text = "".join(_symbol(c) for c in letters)
            body += f"\\mathrm{{{text}}}" if roman and len(text.strip()) > 1 else text
        if script:
            sign = "^" if script > 0 else "_"
            scripts[sign] = scripts.get(sign, "") + body.strip()
        elif body.strip() or not scripts:
            flush()
            out.append(body)
    flush()
    return re.sub(r"\s+", " ", "".join(out)).strip()


def _symbol(char: Char) -> str:
    if char.tex:
        return char.tex
    if len(char.text) == 1 and char.text.isascii() and char.text.isupper():
        if BLACKBOARD_FONT.match(char.font):
            return f"\\mathbb{{{char.text}}}"
        if SYMBOL_FONT.match(char.font):
            return f"\\mathcal{{{char.text}}}"
    return LATEX_ESCAPES.get(char.text, char.text)


def _level(item: tuple[Char, Line]) -> int:
    char, line = item
    return 0 if char is SPACE else _script(char, line)
