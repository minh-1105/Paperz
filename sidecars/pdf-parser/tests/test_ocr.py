"""Words in pictures, read by OCR. Only with the `full` extra (`uv sync --extra full`)."""

from pathlib import Path

import pytest
from PIL import Image

from pdf_parser import ocr, raster, schema
from pdf_parser.chars import Box
from pdf_parser.document import parse

from .test_server import call

pytestmark = pytest.mark.skipif(not ocr.available(), reason="needs the full extra (OCR)")

REPO = Path(__file__).resolve().parents[3]
PICTURE = REPO / "tests/fixtures/pdf/synthetic-figure/figure.png"
PAPER = REPO / "tests/fixtures/pdf/synthetic-raster/main.pdf"
WORDS = ["Training loss", "Our method", "Baseline", "Epoch", "Loss value"]


def test_the_words_of_a_picture_are_read_and_ticks_are_not() -> None:
    found = raster.read_image(PICTURE)
    assert [label.text for label in found.labels] == WORDS
    loss = found.labels[4]
    assert loss.rotation == 90
    assert loss.box.height > loss.box.width
    # Measured in points at 72 dpi: the picture was rendered at 200 dpi without a dpi
    # record, so a point is a pixel.
    with Image.open(PICTURE) as image:
        assert (found.width, found.height) == image.size
    epoch = found.labels[3]
    assert 20 < epoch.size < 35
    # The x title has room on both sides; the legend entry starts at its marker.
    assert min(found.rooms[3]) > 50
    assert found.rooms[1][0] < 5


def ink(image: Image.Image, box: Box) -> int:
    gray = image.convert("L")
    crop = gray.crop((int(box.x0), int(box.top), int(box.x1), int(box.bottom)))
    return sum(crop.histogram()[:128])


def test_painting_over_takes_the_words_away(tmp_path: Path) -> None:
    found = raster.read_image(PICTURE)
    epoch = found.labels[3]
    out = tmp_path / "clean.png"
    raster.clean_image(PICTURE, out, [(epoch.box, epoch.size)])
    with Image.open(PICTURE) as before, Image.open(out) as after:
        assert ink(before, epoch.box) > 50
        assert ink(after, epoch.box) == 0
        # The other words stay.
        title = found.labels[0].box
        assert ink(after, title) == ink(before, title)


def test_figure_labels_of_a_picture_are_raster() -> None:
    result = call("figure_labels", {"path": str(PICTURE)})
    assert not result.is_error, result
    found = result.structured_content
    assert found is not None
    assert found["kind"] == "raster"
    assert [label["text"] for label in found["labels"]] == WORDS


def test_clean_image_writes_a_png(tmp_path: Path) -> None:
    region = {"page": 1, "x0": 240, "top": 375, "x1": 340, "bottom": 410, "size": 25, "lines": 1}
    out = tmp_path / "x.png"
    result = call("clean_image", {"path": str(PICTURE), "out_path": str(out), "regions": [region]})
    assert not result.is_error, result
    with Image.open(out) as image:
        assert image.format == "PNG"


def test_a_picture_figure_of_a_pdf_paper_gets_raster_labels() -> None:
    parsed = parse(PAPER, None)
    figures = [
        b for s in parsed.document.sections for b in s.blocks if isinstance(b, schema.Figure)
    ]
    assert len(figures) == 1
    labels = figures[0].labels
    assert [label.text for label in labels] == WORDS
    assert all(label.kind == "raster" for label in labels)
    units = {u.id: u for u in parsed.layout.units if u.drawn is not None}
    assert set(units) == {label.id for label in labels}
    assert units[labels[4].id].drawn.rotation == 90  # type: ignore[union-attr]


def test_raster_patches_paint_a_label_over_on_its_page(tmp_path: Path) -> None:
    parsed = parse(PAPER, None)
    unit = next(u for u in parsed.layout.units if u.drawn is not None and u.id.endswith(".l4"))
    r = unit.regions[0]
    patch = {
        "name": "epoch",
        "page": r.page,
        "x0": r.x0 - 3,
        "top": r.top - 3,
        "x1": r.x1 + 3,
        "bottom": r.bottom + 3,
        "label": {"page": r.page, "x0": r.x0, "top": r.top, "x1": r.x1, "bottom": r.bottom},
        "size": r.size,
    }
    result = call(
        "raster_patches", {"path": str(PAPER), "out_dir": str(tmp_path), "patches": [patch]}
    )
    assert not result.is_error, result
    with Image.open(tmp_path / "epoch.png") as image:
        width, height = image.size
        # The patch is the area at the render scale, and has no ink left.
        assert width == pytest.approx((r.x1 - r.x0 + 6) * raster.PAGE_SCALE, abs=2)
        assert height == pytest.approx((r.bottom - r.top + 6) * raster.PAGE_SCALE, abs=2)
        assert ink(image, Box(0, 0, width, height)) == 0


def test_patch_names_cannot_leave_the_folder(tmp_path: Path) -> None:
    patch = {
        "name": "../x",
        "page": 1,
        "x0": 0,
        "top": 0,
        "x1": 10,
        "bottom": 10,
        "label": {"page": 1, "x0": 1, "top": 1, "x1": 9, "bottom": 9},
        "size": 5,
    }
    result = call(
        "raster_patches", {"path": str(PAPER), "out_dir": str(tmp_path), "patches": [patch]}
    )
    assert result.is_error
