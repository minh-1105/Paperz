"""Layouts other than two even columns: margins, tables of contents, coloured boxes, diagrams
without a caption, algorithms, numbered equations."""

from pathlib import Path

import pypdfium2 as pdfium

from pdf_parser.chars import SPACE, Box, Page, read_page
from pdf_parser.contents import contents_entries
from pdf_parser.floats import Float, Footnote, Metrics, take_floats
from pdf_parser.headings import caption_label, heading
from pdf_parser.layout import Line, order_lines, split_lines
from pdf_parser.overlay import regions

from .test_drawn import draw
from .test_rules import chars, line, page, prose

BODY = Metrics(10, 12)
WORDS = "words of running text that go on to fill the line "


def block(x: float, top: float, count: int, width: int, step: float = 12) -> list[Line]:
    """`count` lines of text of `width` characters, one under the other."""
    text = (WORDS * 5)[:width].strip()
    return [line(text, x, top + i * step) for i in range(count)]


def empty(graphics: list[Box] | None = None, rules: list[Box] | None = None) -> Page:
    return Page(1, 600, 800, [], rules or [], graphics or [])


def test_the_margin_is_not_mixed_into_the_text() -> None:
    main = block(200, 100, 20, 70)
    margin = block(40, 105, 10, 24, 14)
    ordered = order_lines(empty(), [*margin, *main], 0)
    assert [x.aside for x in ordered] == [False] * 20 + [True] * 10
    items = take_floats(empty(), ordered, BODY)
    assert isinstance(items[-1], Footnote)
    assert len(items[-1].lines) == 10


def test_the_first_column_of_a_table_is_not_a_margin() -> None:
    cells = block(40, 100, 10, 24)
    ordered = order_lines(empty(), [*cells, *block(200, 100, 10, 70)], 0)
    assert not any(x.aside for x in ordered)


def test_three_columns_are_read_one_after_the_other() -> None:
    columns = [block(x, 100, 10, 32) for x in (40, 220, 400)]
    mixed = [columns[c][i] for i in range(10) for c in range(3)]
    ordered = order_lines(empty(), mixed, 0)
    assert [x.column for x in ordered] == [0] * 10 + [1] * 10 + [2] * 10


def test_a_table_over_two_of_three_columns_leaves_the_third_alone() -> None:
    first, second = block(40, 100, 4, 32), block(220, 100, 4, 32)
    table = block(40, 160, 6, 68)
    third = block(400, 100, 20, 32)
    below = [*block(40, 244, 8, 32), *block(220, 244, 8, 32)]
    pieces = sorted([*first, *second, *table, *third, *below], key=lambda x: x.base)
    ordered = order_lines(empty(), pieces, 0)
    assert ordered[-20:] == third
    assert len({x.column for x in third}) == 1
    assert all(x in ordered[:-20] for x in table)


def test_a_large_first_letter_goes_back_to_its_word() -> None:
    cap = line("T", 40, 124, 40)
    beside = [line("his is the first line of it", 62, 100), *block(62, 112, 2, 50)]
    text = [cap, *beside, *block(40, 136, 6, 55)]
    ordered = order_lines(empty(), text, 0)
    assert ordered[0].text.startswith("This is")
    assert cap not in ordered
    # The lines beside the letter are not indented.
    assert all(x.left == x.box.x0 for x in ordered[1:3])


def test_lines_across_the_columns_stay_one_paragraph() -> None:
    across = block(40, 100, 4, 110)
    last = line("its short end.", 40, 148)
    columns = [*block(40, 200, 8, 50), *block(310, 200, 8, 50)]
    ordered = order_lines(empty(), [*across, last, *columns], 0)
    assert len({x.column for x in ordered[:5]}) == 1
    assert ordered[4] is last


def entry(text: str, number: str, y: float) -> list[Line]:
    row = [line(text, 50, y), line(number, 540, y)]
    for piece in row:
        piece.left, piece.right = 50, row[1].box.x1
    return row


def test_the_entries_of_a_table_of_contents() -> None:
    contents = [line("Contents", 50, 80), *entry("1 Introduction", "3", 100)]
    contents += [line("1.1 Purpose . . . . . . . . 4", 50, 112), *entry("2 Method", "5", 124)]
    text = [line("1 Introduction", 50, 160), *block(50, 180, 3, 90)]
    found = contents_entries([[*contents, *text]])
    assert [x for e in found for x in e.lines] == contents
    assert [(e.number, e.text, e.page, e.dots) for e in found] == [
        (None, "Contents", None, False),
        ("1", "Introduction", "3", False),
        ("1.1", "Purpose", "4", True),
        ("2", "Method", "5", False),
    ]
    assert [e.title for e in found] == [True, False, False, False]
    # The number stays; the title starts after it.
    assert found[1].start == 10


def test_an_entry_on_two_lines_is_one() -> None:
    contents = [line("Contents", 50, 80), *entry("1 Introduction", "3", 100)]
    contents += [line("2 A title that goes on", 50, 112), *entry("over the next line", "5", 124)]
    found = contents_entries([contents])
    assert [(e.text, e.page) for e in found[1:]] == [
        ("Introduction", "3"),
        ("A title that goes on over the next line", "5"),
    ]


def test_a_section_called_contents_is_not_a_table_of_contents() -> None:
    lines = [line("Contents", 50, 80), *block(50, 100, 5, 90)]
    assert contents_entries([lines]) == []


def test_text_in_a_coloured_box_is_text() -> None:
    inside = block(60, 100, 4, 90)
    for x in inside:
        x.left, x.right = 40, 560
    frame = Box(40, 80, 560, 150)
    items = take_floats(empty([frame]), inside, BODY)
    assert items == inside
    # A translation stays inside the box.
    assert all(x.right == x.box.x1 and x.left == x.box.x0 for x in inside)


def test_a_diagram_without_a_caption_is_one_figure() -> None:
    boxes = [Box(60 + 100 * i, 100 + 60 * j, 140 + 100 * i, 130 + 60 * j)
             for i in range(3) for j in range(2)]  # fmt: skip
    arrows = [Box(140 + 100 * i, 114, 160 + 100 * i, 118) for i in range(2)]
    arrows.append(Box(298, 130, 302, 160))
    lower = Box(140, 174, 260, 178)
    word = line("Encoder", 70, 118)
    items = take_floats(empty([*boxes, *arrows, lower]), [word], BODY)
    assert [(x.kind, x.picture) for x in items if isinstance(x, Float)] == [
        ("figure", Box(60, 100, 340, 190))
    ]
    assert word not in items


def test_an_algorithm_is_a_picture_whose_lines_are_units() -> None:
    rules = [Box(50, y, 400, y + 0.5) for y in (90, 106, 150)]
    title = line("Algorithm 1 Training", 50, 102)
    steps = [line("1: while not done do", 55, 120), line("2: merge the pair", 65, 134)]
    items = take_floats(empty(rules=rules), [title, *steps, prose(200)], BODY)
    found = items[0]
    assert isinstance(found, Float)
    assert found.algorithm
    assert found.caption == [title]
    assert not any(step in items for step in steps)
    # Without their numbers.
    assert [c.lines[0].text for c in found.cells] == ["while not done do", "merge the pair"]


def test_a_long_title_of_an_algorithm() -> None:
    rules = [Box(50, y, 400, y + 0.5) for y in (90, 142, 190)]
    title = [line("Algorithm 1 Training", 50, 102), *block(50, 114, 3, 60)]
    steps = [line("1: while not done do", 55, 156), line("2: merge the pair", 65, 170)]
    found = take_floats(empty(rules=rules), [*title, *steps, prose(240)], BODY)[0]
    assert isinstance(found, Float)
    assert found.caption == title
    assert len(found.cells) == 2


def test_everything_on_the_line_of_an_equation_number_is_the_equation() -> None:
    parts = [line("Q = XW, K = XW,", 45, 100), line("+ M V, (12)", 300, 100)]
    above = line("QK", 310, 93)
    for x in (*parts, above):
        x.left, x.right = 40, parts[1].box.x1
    items = take_floats(page(), [*parts, above], BODY)
    assert [type(x) for x in items] == [Float]


def test_a_sentence_that_ends_with_a_number_is_text() -> None:
    sentence = line("which follows from the bound that was shown in equation (3)", 40, 100)
    sentence.left, sentence.right = 40, sentence.box.x1
    assert take_floats(page(), [sentence], BODY) == [sentence]


def test_a_wide_row_of_a_table_does_not_end_it() -> None:
    rules = [Box(40, y, 400, y + 0.5) for y in (80, 160)]
    row = line("Web crawl of pages", 40, 100)
    row.chars += [SPACE, *chars("the largest volume of all of them", row.box.x1 + 10, 100)]
    second = row.box.x1 + 10
    row.refresh()
    under = line("content is spam", second, 112)
    for x in (row, under):
        x.left, x.right = 40, row.box.x1
    caption = line("Table 1: Sources.", 100, 175)
    caption.left, caption.right = 40, row.box.x1
    items = take_floats(empty(rules=rules), [row, under, caption], BODY)
    assert [x.kind for x in items if isinstance(x, Float)] == ["table"]
    assert row not in items


def test_a_caption_without_a_mark_is_told_by_its_bold_label() -> None:
    caption = Line([*chars("Figure 1", 0, 0, font="Times-Bold"), SPACE], 1)
    caption.chars += chars("Loss by size", 50, 0)
    assert caption_label(caption) == ("Figure", 9)
    assert caption_label(line("Figure 1 shows the loss", 0, 0)) is None


def test_italic_numbered_headings() -> None:
    assert heading(line("2.1. Learning methods", 0, 0, font="Times-Italic"), 10) == (
        "Learning methods",
        2,
    )
    assert heading(line("2.1. Learning methods", 0, 0), 10) is None


def test_what_is_clipped_away_does_not_count_as_drawn(tmp_path: Path) -> None:
    path = draw(tmp_path / "a.pdf", "q 20 20 30 30 re W n 0 0 m 190 90 l 190 0 l f Q")
    pdf = pdfium.PdfDocument(path.read_bytes())
    drawn = read_page(pdf[0], 1).graphics
    pdf.close()
    assert [(round(b.x0), round(b.top), round(b.x1), round(b.bottom)) for b in drawn] == [
        (20, 50, 50, 80)
    ]


def test_a_region_has_the_colour_of_its_text(tmp_path: Path) -> None:
    text = "BT /F 10 Tf 20 50 Td (Title) Tj ET"
    for color, wanted in (("1 1 1 rg", "FFFFFF"), ("0 0 0 rg", None)):
        pdf = pdfium.PdfDocument(draw(tmp_path / "a.pdf", f"{color} {text}").read_bytes())
        (found,) = regions(split_lines(read_page(pdf[0], 1)))
        pdf.close()
        assert found.color == wanted
