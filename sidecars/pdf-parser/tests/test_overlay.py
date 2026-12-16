"""Unit regions recorded while parsing, and stripping the text inside them."""

from pathlib import Path

import pypdfium2 as pdfium

from pdf_parser import schema
from pdf_parser.document import Parsed
from pdf_parser.overlay import Region, strip

from .conftest import TWO_COLUMN


def _text(path: Path, page: int) -> str:
    pdf = pdfium.PdfDocument(path.read_bytes())
    try:
        textpage = pdf[page - 1].get_textpage()
        return textpage.get_text_range()
    finally:
        pdf.close()


def test_every_translatable_unit_has_regions_on_its_pages(parsed: Parsed) -> None:
    layout = parsed.layout
    assert len(layout.pages) >= 1
    units = {unit.id: unit for unit in layout.units}
    for section in parsed.document.sections:
        for block in section.blocks:
            if isinstance(block, schema.Paragraph):
                assert block.id in units, block.id
    for unit in layout.units:
        assert unit.regions, unit.id
        for region in unit.regions:
            page = layout.pages[region.page - 1]
            assert 0 <= region.x0 < region.x1 <= page.width + 1, unit.id
            assert 0 <= region.top < region.bottom <= page.height + 1, unit.id
            assert region.lines >= 1


def test_headings_and_captions_are_placed(parsed: Parsed) -> None:
    ids = {unit.id for unit in parsed.layout.units}
    titled = [s for s in parsed.document.sections if s.heading and s.heading != "Abstract"]
    assert any(f"{s.id}.h" in ids for s in titled)
    labels = [unit.label for unit in parsed.layout.units if unit.label]
    assert any(label.lower().startswith(("fig", "table")) for label in labels), labels
    assert "•" in labels, labels
    numbers = {unit.id: unit.label for unit in parsed.layout.units if unit.id.endswith(".h")}
    assert "1" in numbers.values() and "1.1" in numbers.values(), numbers


def test_a_paragraph_across_columns_has_one_region_per_column(parsed: Parsed) -> None:
    columns = [unit for unit in parsed.layout.units if len(unit.regions) > 1]
    for unit in columns:
        places = [(r.page, r.x0) for r in unit.regions]
        assert len(set(places)) == len(places), unit.id


def test_strip_removes_only_the_text_inside_the_regions(parsed: Parsed, tmp_path: Path) -> None:
    paragraph = next(
        block
        for section in parsed.document.sections
        for block in section.blocks
        if isinstance(block, schema.Paragraph) and len(block.text) > 200
    )
    unit = next(unit for unit in parsed.layout.units if unit.id == paragraph.id)
    page = unit.regions[0].page
    before = _text(TWO_COLUMN, page)
    target = tmp_path / "stripped.pdf"
    result = strip(TWO_COLUMN, target, unit.regions)
    assert result.removed > 0
    after = _text(target, page)
    words = paragraph.text.split()[:4]
    probe = " ".join(w for w in words if "⟦" not in w)
    assert probe and probe in " ".join(before.split())
    assert probe not in " ".join(after.split())
    # The title, on the first page, is outside the regions and stays.
    assert "Linear-Time Attention" in " ".join(_text(target, 1).split())


def test_strip_with_no_regions_copies_the_file(tmp_path: Path) -> None:
    target = tmp_path / "copy.pdf"
    result = strip(TWO_COLUMN, target, [])
    assert result.removed == 0
    assert _text(target, 1) == _text(TWO_COLUMN, 1)


def test_regions_outside_the_document_are_ignored(tmp_path: Path) -> None:
    far = Region(page=99, x0=0, top=0, x1=10, bottom=10, size=10, lines=1)
    assert strip(TWO_COLUMN, tmp_path / "x.pdf", [far]).removed == 0
