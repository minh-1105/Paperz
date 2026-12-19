"""Parsing the synthetic two-column paper (see its main.tex for the expected text)."""

import re
from pathlib import Path

import pytest
from PIL import Image

from pdf_parser import schema
from pdf_parser.document import Parsed, PdfError, parse

from .conftest import REPO, TWO_COLUMN

FILLER = (
    "The kernel approximation replaces the quadratic product by two linear ones, so that the "
    "memory grows with the length of the document and not with its square."
)


def section(parsed: Parsed, heading: str) -> schema.Section:
    found = [s for s in parsed.document.sections if s.heading == heading]
    assert len(found) == 1, [s.heading for s in parsed.document.sections]
    return found[0]


def paragraphs(section: schema.Section) -> list[str]:
    return [b.text for b in section.blocks if isinstance(b, schema.Paragraph)]


def plain(parsed: Parsed, text: str) -> str:
    """`text` with the placeholders replaced by their values."""
    values = parsed.document.placeholders
    return re.sub(r"⟦(\w+)⟧", lambda m: f"<{values[m[1]].value}>", text)


def test_title_and_authors(parsed: Parsed) -> None:
    assert parsed.document.title == "Linear-Time Attention for Long Documents"
    assert parsed.document.authors == ["Ada Example", "Alan van Sample"]


def test_sections_in_reading_order(parsed: Parsed) -> None:
    assert [(s.id, s.heading, s.level) for s in parsed.document.sections] == [
        ("s1", "Abstract", 1),
        ("s2", "Introduction", 1),
        ("s3", "Contributions", 2),
        ("s4", "Method", 1),
        ("s5", "Experiments", 1),
        ("s6", "Acknowledgments", 1),
        ("s7", "Proofs", 1),
    ]
    for s in parsed.document.sections:
        assert [b.id for b in s.blocks] == [f"{s.id}.b{i + 1}" for i in range(len(s.blocks))]


def test_lines_become_whole_paragraphs(parsed: Parsed) -> None:
    assert paragraphs(section(parsed, "Abstract")) == [
        "We present a self-attention mechanism whose cost is linear in the length of the input. "
        "On long documents it is three times faster than the baseline."
    ]
    second = paragraphs(section(parsed, "Introduction"))[-1]
    assert second == (
        f"{FILLER} This second paragraph is long enough to be broken over several lines, and "
        "every hyphenated word must be joined again when the paragraph is put together from "
        f"its lines. {FILLER} {FILLER}"
    )


def test_paragraphs_go_on_over_columns_and_pages(parsed: Parsed) -> None:
    assert paragraphs(section(parsed, "Method"))[-1] == " ".join([FILLER] * 3)
    texts = paragraphs(section(parsed, "Experiments"))
    assert texts == [
        f"Table 1 compares both methods. {' '.join([FILLER] * 4)}",
        *[" ".join([FILLER] * 4)] * 3,
    ]


def test_math_citations_and_urls_become_placeholders(parsed: Parsed) -> None:
    first = paragraphs(section(parsed, "Introduction"))[0]
    # A footnote follows the last paragraph of its column.
    footnote = paragraphs(section(parsed, "Contributions"))[1]
    assert plain(parsed, first) == (
        r"Transformers dominate natural language processing <\cite{1,2}>. However, the cost of "
        "self-attention grows with <n^{2}> in the sequence length <n>, as shown in "
        f"Figure 1.<^{{1}}> {FILLER}"
    )
    assert plain(parsed, footnote) == (
        "<^{1}>The code is available at <https://example.org/code> for everyone."
    )
    method = paragraphs(section(parsed, "Method"))
    assert plain(parsed, method[0]) == (
        "Let <x_{i}> be the input at position <i>. Softmax attention computes"
    )
    kinds = {p.kind for p in parsed.document.placeholders.values()}
    assert kinds == {"math_inline", "citation", "url"}


def test_list_items_are_paragraphs(parsed: Parsed) -> None:
    texts = paragraphs(section(parsed, "Contributions"))
    assert texts[0] == "We make the following contributions:"
    assert texts[2:] == [
        "a kernel approximation of softmax attention that needs only linear memory for long "
        "inputs;",
        "an open implementation.",
    ]


def test_figure_is_cut_out_with_its_labels(parsed: Parsed, assets: Path) -> None:
    figures = [
        b
        for s in parsed.document.sections
        for b in s.blocks
        if isinstance(b, schema.Figure) and b.caption
    ]
    assert [f.caption for f in figures] == [
        "Cost as a function of the sequence length, for the baseline and for our method."
    ]
    asset = figures[0].asset
    assert asset == "figure-1.png"
    with Image.open(assets / asset) as image:
        assert image.width > image.height > 100
    # The words drawn in it are a label of the figure, not a paragraph.
    assert [label.text for label in figures[0].labels] == ["hidden axis label"]
    paragraphs = [
        b for s in parsed.document.sections for b in s.blocks if not isinstance(b, schema.Figure)
    ]
    assert "hidden axis label" not in str(paragraphs)


def test_display_equation_is_kept_as_a_picture(parsed: Parsed, assets: Path) -> None:
    """Its LaTeX cannot be recovered in basic mode, and garbled math must not be translated."""
    blocks = section(parsed, "Method").blocks
    equation = blocks[1]
    assert isinstance(equation, schema.Figure)
    assert equation.caption is None
    assert equation.asset == "equation-1.png"
    assert (assets / equation.asset).exists()
    following = blocks[2]
    assert isinstance(following, schema.Paragraph)
    assert plain(parsed, following.text).startswith("where <ϕ> is the feature map. The kernel")


def test_table_rows(parsed: Parsed) -> None:
    tables = [b for s in parsed.document.sections for b in s.blocks if isinstance(b, schema.Table)]
    assert len(tables) == 1
    assert tables[0].caption == "Speed-up over softmax attention."
    assert tables[0].markdown == (
        "| Model | Length | Speed-up |\n|---|---|---|\n"
        "| Softmax | 4k | 1.0 |\n| Linear attention | 4k | 3.2 |"
    )


def test_references(parsed: Parsed) -> None:
    assert [(r.key, r.text) for r in parsed.document.references] == [
        (
            "1",
            "Carl Writer and Dana Author. All you need is a linear kernel. "
            "In Proceedings of the Example Conference, 2017.",
        ),
        ("2", "Eve Reader. Reading long documents. Journal of Examples, 3(1):1–10, 2019."),
    ]


def test_page_numbers_are_not_text_and_pages_are_recorded(parsed: Parsed) -> None:
    blocks = [b for s in parsed.document.sections for b in s.blocks]
    assert {b.page for b in blocks} == {1, 2}
    assert not [b for b in blocks if isinstance(b, schema.Paragraph) and len(b.text) < 5]


def test_identity(parsed: Parsed) -> None:
    import hashlib

    data = TWO_COLUMN.read_bytes()
    # The same as `paperz_core::cache::hash_fields(&[bytes])`.
    digest = hashlib.sha256(len(data).to_bytes(8, "little") + data).hexdigest()
    assert parsed.document.doc_id == f"sha256:{digest}"
    assert parsed.document.source == schema.Source(kind="pdf_basic", ref="main.pdf")
    assert parsed.warnings == []


def test_without_an_asset_directory_nothing_is_written(tmp_path: Path) -> None:
    document = parse(TWO_COLUMN, None).document
    blocks = [b for s in document.sections for b in s.blocks]
    assert all(b.asset is None for b in blocks if isinstance(b, schema.Figure))
    assert [b.latex for b in blocks if isinstance(b, schema.Equation)] != []
    assert list(tmp_path.iterdir()) == []


def test_unreadable_files(tmp_path: Path) -> None:
    broken = tmp_path / "broken.pdf"
    broken.write_bytes(b"%PDF-1.4 not really")
    with pytest.raises(PdfError, match="not a readable PDF"):
        parse(broken, None)
    with pytest.raises(PdfError, match="cannot read"):
        parse(tmp_path / "missing.pdf", None)


def test_a_scanned_pdf_is_an_error(tmp_path: Path) -> None:
    scan = tmp_path / "scan.pdf"
    Image.new("RGB", (600, 800), "white").save(scan)
    with pytest.raises(PdfError, match="no text"):
        parse(scan, None)


def test_progress_is_reported_per_page() -> None:
    seen: list[tuple[int, int]] = []
    parse(TWO_COLUMN, None, on_progress=lambda done, total: seen.append((done, total)))
    assert seen == [(1, 2), (2, 2)]


def test_fixture_source_is_next_to_the_pdf() -> None:
    assert (REPO / "tests/fixtures/pdf/synthetic-two-column/main.tex").exists()
