"""Recognizing section headings and captions."""

import re

from .chars import SPACE
from .layout import Line

# `Table 1:`, `Fig. 2.`, and IEEE's `TABLE IV` alone on its line, the title on the next.
CAPTION = re.compile(
    r"^(Figure|Fig\.?|Table|Tab\.?)\s*"
    r"(?:([A-Z]?\.?\d+(?:\.\d+)*)\s*[.:|]\s*|([IVXL]{1,6})(?:\s*[.:|]\s*|\s*$))",
    re.I,
)
# `Figure 1 The text`: only the look of the label tells it from a sentence.
UNMARKED_CAPTION = re.compile(
    r"^(Figure|Fig\.?|Table|Tab\.?)\s*([A-Z]?\.?\d+(?:\.\d+)*)\s+(?=\S)", re.I
)
ALGORITHM = re.compile(r"^(Algorithm|Procedure)\s+\d+(?:\.\d+)*\s*[.:]?\s*", re.I)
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


def caption_label(line: Line) -> tuple[str, int] | None:
    """The first word of a caption's label (`Figure`) and how many characters of the line's
    text the label takes; `None` if the line does not start a caption."""
    match = CAPTION.match(line.text)
    if match:
        return match[1], match.end()
    match = UNMARKED_CAPTION.match(line.text)
    if not match:
        return None
    label = [c for c in line.chars[: len(match[0].rstrip())] if c is not SPACE]
    rest = [c for c in line.chars[match.end() :] if c is not SPACE]
    if not label or not rest:
        return None
    bold = all(c.bold for c in label) and not rest[0].bold
    apart = rest[0].x0 - label[-1].x1 > 0.7 * line.size
    return (match[1], match.end()) if bold or (apart and rest[0].text.isupper()) else None


def heading(line: Line, body_size: float) -> tuple[str, int] | None:
    """The heading's text without its number, and its level; `None` for other lines."""
    text = re.sub(r" ([.,:;])", r"\1", line.text)
    # Small capitals leave wide gaps after the larger digits: `4. 1 METHOD`.
    text = SPACED_NUMBER.sub(lambda m: m[0].replace(" ", ""), text)
    bold = line.share("bold") > 0.9
    large = line.size > 1.08 * body_size
    # `2.1. Learning algorithms` in italics, as Elsevier sets it.
    italic = line.share("italic") > 0.6 and re.match(r"\d{1,2}(\.\d{1,2})+\.? ", text) is not None
    if len(text) > 120 or not (bold or large or italic or _capitals(text)):
        return None
    if caption_label(line) or not re.search(r"[^\W\d_]{2}", text):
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
    # Some journals set headings larger, in another font, but not bold.
    short = len(text.split()) <= 10 and line.box.width < 0.8 * (line.right - line.left)
    if line.size > 1.15 * body_size and short and line.box.x0 < line.left + 2:
        return text, 2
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
