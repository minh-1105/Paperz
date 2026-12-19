"""Words drawn inside a PDF figure become figure labels with their place on the page."""

from pathlib import Path

import pytest

from pdf_parser import schema
from pdf_parser.document import Parsed, parse
from pdf_parser.figures import is_words

REPO = Path(__file__).resolve().parents[3]
FIGURE = REPO / "tests/fixtures/pdf/synthetic-figure/main.pdf"


@pytest.fixture(scope="module")
def parsed() -> Parsed:
    return parse(FIGURE, None)


def figure(parsed: Parsed) -> schema.Figure:
    found = [b for s in parsed.document.sections for b in s.blocks if isinstance(b, schema.Figure)]
    assert len(found) == 1
    return found[0]


def test_words_of_an_included_plot_are_labels_and_ticks_are_not(parsed: Parsed) -> None:
    labels = figure(parsed).labels
    assert [label.text for label in labels] == [
        "Training loss",
        "Our method",
        "Baseline",
        "Epoch",
        "Loss value",
    ]
    assert all(label.kind == "vector" for label in labels)
    assert [label.id for label in labels] == [f"{figure(parsed).id}.l{n}" for n in range(1, 6)]


def test_labels_keep_their_box_size_and_rotation(parsed: Parsed) -> None:
    by_text = {label.text: label for label in figure(parsed).labels}
    epoch = by_text["Epoch"]
    assert epoch.box is not None and epoch.box.page == 1
    assert epoch.box.x1 - epoch.box.x0 > epoch.box.bottom - epoch.box.top
    assert epoch.size == pytest.approx(9.96, abs=0.1)
    assert epoch.rotation == 0
    loss = by_text["Loss value"]
    assert loss.rotation == 90
    assert loss.box is not None
    assert loss.box.bottom - loss.box.top > loss.box.x1 - loss.box.x0
    # The y label is left of the x label, the title above it.
    assert loss.box.x1 < epoch.box.x0
    title = by_text["Training loss"].box
    assert title is not None and title.bottom < loss.box.top


def test_labels_are_in_the_layout_with_their_free_room(parsed: Parsed) -> None:
    units = {u.id: u for u in parsed.layout.units if u.drawn is not None}
    labels = figure(parsed).labels
    assert set(units) == {label.id for label in labels}
    epoch = units[labels[3].id]
    assert epoch.drawn is not None
    # The x label has the width of the plot to grow into.
    assert epoch.drawn.before > 30 and epoch.drawn.after > 30
    assert epoch.drawn.in_form  # The plot is an included PDF.
    assert units[labels[4].id].drawn.rotation == 90  # type: ignore[union-attr]
    # The legend entry starts right after its marker.
    assert units[labels[1].id].drawn.before < 5  # type: ignore[union-attr]


def test_only_words_are_labels() -> None:
    assert is_words("Training loss")
    assert is_words("Loss (×10³)")
    assert not is_words("0.5")
    assert not is_words("ms")
    assert not is_words("ReLU")
    assert not is_words("GPU")
    assert not is_words("x")
