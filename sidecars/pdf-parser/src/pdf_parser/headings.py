"""Recognizing section headings and captions."""

import re

from .layout import Line

# `Table 1:`, `Fig. 2.`, and IEEE's `TABLE IV` alone on its line, the title on the next.
CAPTION = re.compile(
    r"^(Figure|Fig\.?|Table|Tab\.?)\s*"
    r"(?:([A-Z]?\.?\d+(?:\.\d+)*)\s*[.:|]\s*|([IVXL]{1,6})(?:\s*[.:|]\s*|\s*$))",
    re.I,
)
NUMBERED = re.compile(
    r"^(\d{1,2}(?:\.\d{1,2}){0,3}|[A-Z](?:\.\d{1,2}){0,3}|[IVX]{1,5})\.?\s+(\S.*)"
)
SPACED_NUMBER = re.compile(r"^(?:\d{1,2}|[A-Z])(?:\. ?\d{1,2})+(?=\s)")
REFERENCES = re.compile(r"^(references|bibliography|literature cited)$", re.I)
KNOWN = re.compile(
    r"^(abstract|introduction|related work|background|methods?|experiments?|results|discussion"
    r"|conclusions?|limitations|references|bibliography|literature cited|acknowledge?ments?"
    r"|appendix|appendices)$",
    re.I,
)


def heading(line: Line, body_size: float) -> tuple[str, int] | None:
    """The heading's text without its number, and its level; `None` for other lines."""
    text = re.sub(r" ([.,:;])", r"\1", line.text)
    # Small capitals leave wide gaps after the larger digits: `4. 1 METHOD`.
    text = SPACED_NUMBER.sub(lambda m: m[0].replace(" ", ""), text)
    bold = line.share("bold") > 0.9
    large = line.size > 1.08 * body_size
    if len(text) > 120 or not (bold or large or _capitals(text)):
        return None
    if CAPTION.match(text) or not re.search(r"[^\W\d_]{2}", text):
        return None
    numbered = NUMBERED.match(text)
    if numbered and text[-1] not in ",;":
        return numbered[2].strip(), min(numbered[1].count(".") + 1, 6)
    name = text.rstrip(".:")
    if KNOWN.match(name):
        return name, 1
    # A heading stands alone; a run-in heading or a sentence ends with punctuation.
    if text[-1] in ".,;:" or not text[0].isupper() or len(text.split()) > 14:
        return None
    if bold and large:
        return text, 1 if line.size > 1.15 * body_size else 2
    return None


def number_of(line: Line) -> str | None:
    """The number a heading line starts with (`2.1`), as `heading` reads it."""
    text = SPACED_NUMBER.sub(lambda m: m[0].replace(" ", ""), line.text)
    numbered = NUMBERED.match(text)
    return numbered[1] if numbered else None


def _capitals(text: str) -> bool:
    """`INTRODUCTION` in capitals or small capitals, as some journals set it."""
    letters = [c for c in text if c.isalpha()]
    return len(letters) > 3 and all(c.isupper() for c in letters)
