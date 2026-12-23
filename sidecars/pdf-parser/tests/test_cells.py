"""The words of tables and algorithms, and taking them off the page."""

from pathlib import Path

import pypdfium2 as pdfium

from pdf_parser.cells import Cell, algorithm_lines, stand_alone, table_cells
from pdf_parser.chars import SPACE, Box, Page
from pdf_parser.layout import Line
from pdf_parser.overlay import Region, strip
from pdf_parser.runs import text_runs

from .test_drawn import draw
from .test_rules import chars

TABLE = Box(40, 80, 400, 200)


def page(rules: list[Box] | None = None) -> Page:
    return Page(1, 600, 800, [], rules or [], [])


def row(y: float, *cells: tuple[str, float]) -> Line:
    """A row of a table: each cell's text and where it starts."""
    out = []
    for text, x in cells:
        out += [SPACE, *chars(text, x, y)] if out else chars(text, x, y)
    return Line(out, 1)


def words(cells: list[Cell]) -> list[str]:
    return [" ".join(line.text for line in cell.lines) for cell in cells]


def test_only_cells_with_words_are_units() -> None:
    rows = [row(100, ("Model", 50), ("Score", 200)), row(112, ("Large", 50), ("28.4", 200))]
    assert words(table_cells(page(), TABLE, rows)) == ["Model", "Score", "Large"]


def test_a_cell_on_two_lines_is_one_unit() -> None:
    rows = [
        row(100, ("Kind", 50), ("What it is", 200)),
        row(118, ("Books", 50), ("Long texts that were", 200)),
        row(130, ("written by people", 200)),
        row(148, ("News", 50), ("Short texts", 200)),
    ]
    found = words(table_cells(page(), TABLE, rows))
    assert "Long texts that were written by people" in found
    assert "News" in found
    assert "Short texts" in found


def test_a_title_over_several_columns_is_not_joined_with_the_first() -> None:
    rows = [
        row(100, ("Results of all", 100)),
        row(112, ("First", 100), ("Second", 140)),
        row(124, ("12", 100), ("14", 140)),
    ]
    assert words(table_cells(page(), TABLE, rows)) == ["Results of all", "First", "Second"]


def test_cells_do_not_grow_over_each_other() -> None:
    rows = [row(100, ("Left", 50), ("Right", 200)), row(112, ("Words", 50), ("Other", 200))]
    found = table_cells(page(), TABLE, rows)
    for left, right in ((found[0], found[1]), (found[2], found[3])):
        assert left.align == right.align == "left"
        # A cell set to the left takes only the room after it.
        assert 0 < left.box.x1 + left.after < right.box.x0


def test_centred_cells_share_the_room_between_them() -> None:
    rows = [
        row(100, ("Left", 60), ("Right", 200)),
        row(112, ("Longer", 55), ("Another", 195)),
    ]
    left, right, *_ = table_cells(page(), TABLE, rows)
    assert left.align == right.align == "center"
    assert left.after > 0
    assert left.box.x1 + left.after < right.box.x0 - right.before


def test_a_full_line_of_an_algorithm_goes_on_in_the_next() -> None:
    lines = [
        row(100, ("1: take the pair of tokens that is found most often in it now", 50)),
        row(112, ("and merge it", 65)),
        row(124, ("2: x = y", 50)),
        row(136, ("3: return the merges", 50)),
    ]
    found = words(algorithm_lines(page(), Box(40, 80, 370, 150), lines))
    assert found == [
        "take the pair of tokens that is found most often in it now and merge it",
        "return the merges",
    ]


def test_a_row_drawn_at_once_is_cut_into_its_cells(tmp_path: Path) -> None:
    """LaTeX draws a row with one operator that moves on between the cells."""
    source = draw(tmp_path / "a.pdf", "BT /F 10 Tf 20 50 Td [(Gone) -3000 (Kept)] TJ ET")
    pdf = pdfium.PdfDocument(source.read_bytes())
    first, second = text_runs(pdf[0])
    pdf.close()
    assert first.x1 < second.x0
    cell = Cell([], first)
    cell.lines = [Line(chars("Gone", first.x0, 50), 1)]
    assert stand_alone(cell, [first, second])
    assert not stand_alone(cell, [first.union(second)])

    target = tmp_path / "out.pdf"
    box = Region(
        page=1, x0=first.x0, top=first.top - 2, x1=first.x1, bottom=first.bottom + 2,
        size=10, lines=1,
    )  # fmt: skip
    assert strip(source, target, [box]).removed == 1
    after = pdfium.PdfDocument(target.read_bytes())
    left = after[0].get_textpage().get_text_bounded().strip()
    (kept,) = text_runs(after[0])
    after.close()
    assert left == "Kept"
    assert abs(kept.x0 - second.x0) < 0.05


def dark(path: Path) -> bool:
    pdf = pdfium.PdfDocument(path.read_bytes())
    lowest = pdf[0].render().to_pil().convert("L").getextrema()[0]
    pdf.close()
    return lowest < 128


def test_the_bar_of_a_fraction_goes_with_its_text(tmp_path: Path) -> None:
    drawn = "BT /F 10 Tf 20 25 Td (Gone) Tj ET 1 w 22 30 m 40 30 l S"
    box = Region(page=1, x0=18, top=60, x1=50, bottom=80, size=10, lines=1)
    target = tmp_path / "out.pdf"
    on_page = draw(tmp_path / "a.pdf", drawn)
    assert strip(on_page, target, [box]).removed == 1
    assert not dark(target)
    # In a form that is moved and is the whole page, too.
    in_form = draw(tmp_path / "b.pdf", "q 1 0 0 1 10 5 cm /X Do Q", drawn)
    moved = Region(page=1, x0=28, top=55, x1=60, bottom=75, size=10, lines=1)
    assert strip(in_form, target, [moved]).removed == 1
    assert not dark(target)


def test_a_line_elsewhere_stays(tmp_path: Path) -> None:
    drawn = "BT /F 10 Tf 20 25 Td (Gone) Tj ET 1 w 100 30 m 140 30 l S"
    source = draw(tmp_path / "a.pdf", drawn)
    box = Region(page=1, x0=18, top=60, x1=50, bottom=80, size=10, lines=1)
    assert strip(source, tmp_path / "out.pdf", [box]).removed == 1
    assert dark(tmp_path / "out.pdf")
