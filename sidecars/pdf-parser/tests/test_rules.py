"""Rules for what real papers contain and the synthetic fixture does not."""

from pdf_parser.chars import BAD, SPACE, Box, Char, Page
from pdf_parser.floats import Float, Footnote, Item, Metrics, table_rows, take_floats
from pdf_parser.headings import heading
from pdf_parser.inline import Inline, Vocabulary
from pdf_parser.layout import Line, order_lines, split_lines

BODY = Metrics(10, 12)
WIDTH = 5.0


def chars(text: str, x: float, y: float, size: float = 10, font: str = "Times") -> list[Char]:
    """Letters of one width; spaces as PDFium reports them."""
    out: list[Char] = []
    for letter in text:
        if letter != " ":
            out.append(Char(letter, x, x + WIDTH * size / 10, y, size, font))
        else:
            out.append(SPACE)
        x += WIDTH * size / 10
    return out


def line(text: str, x: float, y: float, size: float = 10, font: str = "Times") -> Line:
    return Line(chars(text, x, y, size, font), 1, left=100, right=500)


def page(rules: list[Box] | None = None) -> Page:
    return Page(1, 600, 800, [], rules or [], [])


def prose(y: float, text: str = "words of running text ") -> Line:
    return line((text * 4)[:80].strip(), 100, y)


def texts(items: list[Item]) -> list[str]:
    return [item.text if isinstance(item, Line | Float) else item.lines[0].text for item in items]


def test_a_ligature_is_not_cut() -> None:
    """PDFium reports `ffi` as three letters with the box of the whole ligature."""
    ligature = [Char(c, 120, 128.3, 50, 10, "Times") for c in "ffi"]
    found = split_lines(
        Page(1, 600, 800, [*chars("di", 110, 50), *ligature, *chars("cult", 128.3, 50)], [], [])
    )
    assert [x.text for x in found] == ["difficult"]


def test_a_symbol_set_above_its_line_goes_back_into_it() -> None:
    root = Line(chars("√", 148, 95, font="CMSY10"), 1, left=100, right=500)
    host = prose(100, "divide by d and then go on ")
    items = take_floats(page(), [prose(88), root, host, prose(112)], BODY)
    assert len(items) == 3
    assert texts(items)[1].startswith("divide by √d")


def test_a_script_set_below_its_line_follows_its_letter() -> None:
    host = prose(100, "divide by d and then go on ")
    script = Line(chars("k", 155, 105, 5), 1, left=100, right=500)
    items = take_floats(page(), [host, script, prose(112)], BODY)
    assert texts(items)[0].startswith("divide by dk and")


def test_an_equation_in_roman_letters_is_found_by_its_number() -> None:
    items = take_floats(
        page(),
        [prose(100), line("FFN(x) = max(0, xW + b)", 200, 124), line("(2)", 485, 124), prose(148)],
        BODY,
    )
    assert [type(i) for i in items] == [Line, Float, Line]
    assert texts(items)[1] == "FFN(x) = max(0, xW + b) (2)"


def test_an_equation_in_roman_letters_is_found_without_a_number() -> None:
    found = take_floats(
        page(), [prose(100), line("Head(Q, K) = Concat(head, head)W", 200, 124), prose(148)], BODY
    )
    assert [type(i) for i in found] == [Line, Float, Line]


def test_an_indented_sentence_with_an_equals_sign_is_text() -> None:
    found = take_floats(
        page(), [prose(100), line("we set the rate k = 5 for all runs", 130, 124)], BODY
    )
    assert [type(i) for i in found] == [Line, Line]


def test_small_capitals_do_not_break_the_heading_number() -> None:
    assert heading(line("4 . 1 LOW-RANK MATRICES", 100, 50), 10) == ("LOW-RANK MATRICES", 2)
    assert heading(line("A.1. 2 ALIGNMENT MODEL", 100, 50), 10) == ("ALIGNMENT MODEL", 3)


def test_the_second_half_of_a_cut_word_is_not_a_word() -> None:
    lines = [line("we assess the assess-", 100, 50), line("ment of it and more", 100, 62)]
    inline = Inline(Vocabulary(lines), set())
    assert inline.text(lines) == "we assess the assessment of it and more"


def test_drawn_brackets_are_not_cells() -> None:
    cells = [
        line("conv", 100, 50),
        line(BAD, 200, 50),
        line(f"{BAD} 64", 300, 50),
        line(BAD, 200, 62),
    ]
    assert table_rows(cells) == [["conv", "64"]]


def test_a_header_between_the_caption_and_the_first_rule_is_in_the_table() -> None:
    rules = [Box(100, 140, 500, 140.5), Box(100, 180, 500, 180.5)]
    lines = [
        line("Table 1: Results.", 100, 100),
        line("Model", 100, 130),
        line("Score", 300, 130),
        line("Ours", 100, 160),
        line("9", 300, 160),
    ]
    items = take_floats(page(rules), lines, BODY)
    assert len(items) == 1
    assert isinstance(items[0], Float)
    assert items[0].rows == [["Model", "Score"], ["Ours", "9"]]


def test_a_footnote_is_taken_from_the_end_of_the_column() -> None:
    note = line("1 The code is online.", 100, 600, 8)
    items = take_floats(page([Box(100, 588, 200, 588.5)]), [prose(100), note], BODY)
    assert [type(i) for i in items] == [Line, Footnote]


def test_a_title_inside_a_drawing_does_not_bound_the_figure() -> None:
    title = line("Attention Layer", 220, 60, 14, "Times-Bold")
    drawing = Page(1, 600, 800, [], [], [Box(150, 80, 450, 300)])
    items = take_floats(drawing, [title, line("Figure 1: A layer.", 100, 320), prose(400)], BODY)
    assert [type(i) for i in items] == [Float, Line]


def test_text_beside_a_narrow_figure_is_not_its_caption() -> None:
    caption = line("Figure 1: The illustration", 360, 100)
    items = take_floats(page(), [caption, line("The vector is computed as", 100, 112)], BODY)
    assert texts(items) == ["", "The vector is computed as"]


def test_a_wide_space_after_a_sentence_in_a_justified_line_does_not_cut_it() -> None:
    """TeX stretches the space after a full stop most: `framework.    In-` stays one line."""
    # Every line ends at x = 310, the column's right edge; the gap after the stop is 2 sizes.
    first = chars("a deep residual learning framework.", 100, 50)
    second = chars("In-", 310 - 3 * WIDTH, 50)
    full = [line((("words of running text ") * 4)[:42], 100, 50 + 12 * i) for i in (1, 2)]
    pieces = split_lines(Page(1, 600, 800, [*first, *second], [], []))
    found = order_lines(page(), [*pieces, *full], 0)
    assert found[0].text == "a deep residual learning framework. In-"


def test_table_cells_on_one_baseline_stay_apart() -> None:
    cells = [*chars("Method", 100, 50), *chars("Error", 100 + 6 * WIDTH + 18, 50)]
    wide = line("words of running text that fill the column", 100, 62)
    found = order_lines(page(), [*split_lines(Page(1, 600, 800, cells, [], [])), wide], 0)
    assert [x.text for x in found][:2] == ["Method", "Error"]
