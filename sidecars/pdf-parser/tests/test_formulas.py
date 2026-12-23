"""Fractions, roots, exponents and accents within a sentence become LaTeX."""

import pytest

from pdf_parser.chars import SPACE, Box, Char, Page
from pdf_parser.formulas import join_formulas, leading
from pdf_parser.inline import Inline, Vocabulary
from pdf_parser.layout import Line, split_lines
from pdf_parser.symbols import symbol

from .test_rules import chars


def page(rules: list[Box]) -> Page:
    return Page(1, 600, 800, [], rules, [])


def piece(text: str, x: float, y: float, size: float = 10, font: str = "Times") -> Line:
    return Line(chars(text, x, y, size, font), 1)


def text_of(lines: list[Line]) -> tuple[str, dict[str, str]]:
    """The text with its placeholders, and the formulas they stand for."""
    inline = Inline(Vocabulary(lines), set())
    text = inline.text(lines)
    return text, {k: p.value for k, p in inline.placeholders.items()}


@pytest.mark.parametrize(
    ("code", "font", "wanted"),
    [
        (0x50, "CMEX10", "∑"),
        (0x70, "CMSY10", "√"),
        (0x14, "CMSY7", "≤"),
        (0x22, "CMMI10", "ε"),
        (0x16, "CMMIB10", "μ"),
        (ord("P"), "Times", None),
        (ord("x"), "CMMI10", None),
    ],
)
def test_the_codes_of_tex_fonts(code: int, font: str, wanted: str | None) -> None:
    assert symbol(code, font) == wanted


def test_a_fraction_in_a_sentence() -> None:
    row = piece("the rate of growth is", 50, 100)
    after = piece("for all of them", 180, 100)
    over, under = piece("a", 166, 96, 7, "CMMI7"), piece("b", 166, 104.5, 7, "CMMI7")
    drawn = page([Box(165, 97.3, 171, 97.7)])
    lines = join_formulas(drawn, [row, over, under, after])
    _, formulas = text_of(lines)
    assert formulas == {"M1": "\\frac{a}{b}"}
    # Its letters are no longer lines of their own, nor its bar a rule.
    assert len(lines) == 3
    assert drawn.rules == []


def test_an_underlined_word_is_not_a_fraction() -> None:
    lines = [piece("the first line of the text", 50, 88), piece("an underlined word here", 50, 100)]
    joined = join_formulas(page([Box(65, 91, 115, 91.4)]), lines)
    assert [x.text for x in joined] == [x.text for x in lines]


def test_a_root_in_a_sentence() -> None:
    row = piece("we divide it by", 50, 100)
    sign = Line([Char("√", 130, 135, 92, 10, "CMSY10", top=91.8, bottom=102)], 1)
    inside = piece("d", 136, 100, font="CMMI10")
    after = piece("and then go on", 146, 100)
    lines = join_formulas(page([Box(135, 91.8, 141, 92.2)]), [row, sign, inside, after])
    _, formulas = text_of(lines)
    assert "\\sqrt{d}" in "".join(formulas.values())


def test_an_accent_goes_over_its_letter() -> None:
    letter = Char("m", 100, 108, 100, 10, "CMMI10")
    accent = Char("ˆ", 101.5, 106.5, 100, 10, "CMR10")
    before = chars("the estimate", 30, 100)
    row = Line([*before, SPACE, accent, letter, SPACE, *chars("is good", 113, 100)], 1)
    _, formulas = text_of(join_formulas(page([]), [row]))
    assert "\\hat{m}" in "".join(formulas.values())


def test_lines_with_a_tall_formula_may_be_further_apart() -> None:
    plain = piece("some words", 50, 100)
    tall = Char("a/b", 50, 56, 100, 10, "", top=85, bottom=108, tex="\\frac{a}{b}")
    assert leading([plain]) == 1
    assert leading([Line([tall], 1)]) == pytest.approx(2.3)


def spaced(first: str, second: str, gap: float, seen: bool) -> str:
    """The text of two characters `gap` font sizes apart; `seen`: PDFium reports a space."""
    a = Char(first, 100, 105, 50, 10, "Times")
    x = 105 + 10 * gap
    b = Char(second, x, x + 5, 50, 10, "Times")
    row = [a, SPACE, b] if seen else [a, b]
    return " | ".join(x.text for x in split_lines(Page(1, 600, 800, row, [], [])))


def test_a_gap_between_digits_is_wider_than_one_between_words() -> None:
    assert spaced("1", "1", 0.25, seen=False) == "11"
    assert spaced("1", "1", 0.25, seen=True) == "1 1"
    assert spaced("a", "b", 0.25, seen=False) == "a b"
