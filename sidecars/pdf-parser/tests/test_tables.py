from pathlib import Path

import pytest

from pdf_parser import schema
from pdf_parser.document import Parsed, parse
from pdf_parser.headings import CAPTION

REPO = Path(__file__).resolve().parents[3]
TABLES = REPO / "tests/fixtures/pdf/synthetic-tables/main.pdf"


@pytest.fixture(scope="module")
def tables(tmp_path_factory: pytest.TempPathFactory) -> list[schema.Table]:
    parsed: Parsed = parse(TABLES, tmp_path_factory.mktemp("assets"))
    blocks = [b for s in parsed.document.sections for b in s.blocks]
    return [b for b in blocks if isinstance(b, schema.Table)]


def test_a_label_alone_on_its_line_takes_the_title_under_it(tables: list[schema.Table]) -> None:
    assert tables[0].caption == "ATTACK RESULTS ACROSS TIERS (MEAN OF THREE RUNS)"
    assert tables[0].markdown == (
        "| Attack | Tier | Rate |\n"
        "|---|---|---|\n"
        "| Poisoning | T0 | 100.0 |\n"
        "| Hijacking | T1 | 49.1 |"
    )


def test_a_table_drawn_as_a_picture_is_read_from_its_text(tables: list[schema.Table]) -> None:
    assert len(tables) == 2
    assert tables[1].caption == "Latency and accuracy of the two agents."
    assert tables[1].markdown == (
        "| Method | Latency | Accuracy |\n"
        "|---|---|---|\n"
        "| Baseline | 5.45 | 71.2 |\n"
        "| Guarded | 8.91 | 93.6 |"
    )


@pytest.mark.parametrize(
    ("text", "matches"),
    [
        ("Table 2: Results", True),
        ("Fig. 3. A plot", True),
        ("TABLE IV", True),
        ("TABLE II: Results", True),
        ("Table viewing is slow", False),
        ("Tables I to III show", False),
        ("Figure 2 shows the result", False),
    ],
)
def test_caption_labels(text: str, matches: bool) -> None:
    assert (CAPTION.match(text) is not None) == matches
