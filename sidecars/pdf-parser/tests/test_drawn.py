"""Labels and stripping on small pages drawn here: what real figures do that the fixtures
do not (letters one by one, Type 3 fonts, labels on several lines, legends)."""

from io import BytesIO
from pathlib import Path

import pypdfium2 as pdfium
import pytest
from PIL import Image, ImageChops, ImageDraw
from pypdf import PdfWriter
from pypdf.generic import (
    ArrayObject,
    DictionaryObject,
    FloatObject,
    NameObject,
    NumberObject,
    StreamObject,
)

from pdf_parser import ocr, overlay
from pdf_parser.chars import SPACE, Box, Char, read_page
from pdf_parser.figures import is_words, read_figure
from pdf_parser.inline import latex
from pdf_parser.layout import Line
from pdf_parser.overlay import Region, strip


def _type3(writer: PdfWriter) -> DictionaryObject:
    """A font whose every glyph is a black square."""
    glyph = StreamObject()
    glyph.set_data(b"600 0 0 0 500 500 d1 0 0 500 500 re f")
    return DictionaryObject(
        {
            NameObject("/Type"): NameObject("/Font"),
            NameObject("/Subtype"): NameObject("/Type3"),
            NameObject("/FontBBox"): ArrayObject([NumberObject(n) for n in (0, 0, 500, 500)]),
            NameObject("/FontMatrix"): ArrayObject(
                [FloatObject(n) for n in (0.001, 0, 0, 0.001, 0, 0)]
            ),
            NameObject("/CharProcs"): DictionaryObject(
                {NameObject("/sq"): writer._add_object(glyph)}
            ),
            NameObject("/Encoding"): DictionaryObject(
                {
                    NameObject("/Type"): NameObject("/Encoding"),
                    NameObject("/Differences"): ArrayObject([NumberObject(65), NameObject("/sq")]),
                }
            ),
            NameObject("/FirstChar"): NumberObject(65),
            NameObject("/LastChar"): NumberObject(65),
            NameObject("/Widths"): ArrayObject([NumberObject(600)]),
        }
    )


def draw(path: Path, content: str, form: str = "") -> Path:
    """A page of 200 × 100 points with `content`; fonts F (Helvetica) and T (Type 3), and the
    form X, of 100 × 50 points, with the content `form`."""
    writer = PdfWriter()
    page = writer.add_blank_page(200, 100)
    helvetica = DictionaryObject(
        {
            NameObject("/Type"): NameObject("/Font"),
            NameObject("/Subtype"): NameObject("/Type1"),
            NameObject("/BaseFont"): NameObject("/Helvetica"),
            NameObject("/Encoding"): NameObject("/WinAnsiEncoding"),
        }
    )
    fonts = DictionaryObject(
        {NameObject("/F"): helvetica, NameObject("/T"): writer._add_object(_type3(writer))}
    )
    resources = DictionaryObject({NameObject("/Font"): fonts})
    drawn = StreamObject()
    drawn.set_data(form.encode("latin-1"))
    drawn[NameObject("/Type")] = NameObject("/XObject")
    drawn[NameObject("/Subtype")] = NameObject("/Form")
    drawn[NameObject("/BBox")] = ArrayObject([NumberObject(n) for n in (0, 0, 100, 50)])
    drawn[NameObject("/Resources")] = DictionaryObject({NameObject("/Font"): fonts})
    forms = DictionaryObject({NameObject("/X"): writer._add_object(drawn)})
    resources[NameObject("/XObject")] = forms
    page[NameObject("/Resources")] = resources
    stream = StreamObject()
    stream.set_data(content.encode("latin-1"))
    page[NameObject("/Contents")] = writer._add_object(stream)
    out = BytesIO()
    writer.write(out)
    path.write_bytes(out.getvalue())
    return path


def render(path: Path) -> Image.Image:
    pdf = pdfium.PdfDocument(path.read_bytes())
    try:
        return pdf[0].render(scale=2).to_pil().convert("RGB")
    finally:
        pdf.close()


def texts(path: Path) -> list[str]:
    return [label.text for label in read_figure(path).labels]


def test_stripping_leaves_everything_else_as_it_was(tmp_path: Path) -> None:
    before = "0.2 0.4 0.4 rg 5 5 30 20 re f BT /T 10 Tf 10 80 Td (AAA) Tj ET "
    gone = "BT /F 10 Tf 60 40 Td (Gone) Tj ET "
    source = draw(tmp_path / "a.pdf", before + gone)
    wanted = draw(tmp_path / "b.pdf", before)
    target = tmp_path / "out.pdf"
    box = Region(page=1, x0=60, top=50, x1=90, bottom=62, size=10, lines=1)
    assert strip(source, target, [box]).removed == 1
    assert ImageChops.difference(render(target), render(wanted)).getbbox() is None


@pytest.mark.parametrize("last", ["[-300 (Stay)] TJ", "(Stay) Tj"])
def test_text_after_stripped_text_keeps_its_place(tmp_path: Path, last: str) -> None:
    source = draw(tmp_path / "a.pdf", f"BT /F 10 Tf 20 50 Td [50 (Gone) 20 (now)] TJ {last} ET")
    target = tmp_path / "out.pdf"
    pdf = pdfium.PdfDocument(source.read_bytes())
    first, kept = (o.get_bounds() for o in pdf[0].get_objects())
    pdf.close()
    box = Region(page=1, x0=first[0], top=40, x1=first[2], bottom=52, size=10, lines=1)
    assert strip(source, target, [box]).removed == 1
    after = pdfium.PdfDocument(target.read_bytes())
    (left,) = (o.get_bounds() for o in after[0].get_objects())
    after.close()
    assert left == pytest.approx(kept, abs=0.05)


def test_text_in_an_included_figure_is_taken_off_where_it_is_drawn(tmp_path: Path) -> None:
    kept = "0.9 0.5 0.5 rg 0 0 60 30 re f 0 g BT /T 10 Tf 40 10 Td (A) Tj ET "
    gone = "BT /F 10 Tf 5 10 Td (Gone) Tj ET "
    # The same form twice: only the upper one loses its text.
    twice = "q 1 0 0 1 10 50 cm /X Do Q q 1 0 0 1 10 5 cm /X Do Q "
    source = draw(tmp_path / "a.pdf", twice, kept + gone)
    lower = "BT /F 10 Tf 15 15 Td (Gone) Tj ET "
    wanted = draw(tmp_path / "b.pdf", twice + lower, kept)
    target = tmp_path / "out.pdf"
    box = Region(page=1, x0=14, top=30, x1=42, bottom=43, size=10, lines=1)
    assert strip(source, target, [box]).removed == 1
    assert ImageChops.difference(render(target), render(wanted)).getbbox() is None


def test_text_that_cannot_be_taken_off_a_figure_is_covered(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    source = draw(tmp_path / "a.pdf", "/X Do", "BT /F 10 Tf 5 10 Td (Gone) Tj ET")
    target = tmp_path / "out.pdf"
    monkeypatch.setattr(overlay, "unshow", lambda *_: False)
    box = Region(page=1, x0=4, top=80, x1=32, bottom=93, size=10, lines=1)
    assert strip(source, target, [box]).removed == 1
    assert render(target).getextrema() == ((255, 255),) * 3


def test_text_clipped_away_is_not_read(tmp_path: Path) -> None:
    form = "BT /F 10 Tf 5 10 Td (Shown) Tj ET BT /F 10 Tf 5 60 Td (Hidden) Tj ET"
    path = draw(tmp_path / "a.pdf", "/X Do", form)
    assert texts(path) == ["Shown"]
    pdf = pdfium.PdfDocument(path.read_bytes())
    page = read_page(pdf[0], 1)
    pdf.close()
    assert "".join(c.text for c in page.chars).strip() == "Shown"


def test_a_base_has_one_script_of_each_kind() -> None:
    font = "CMMI10"
    # A subscript written in two parts with a space between them, as PDFium gives it.
    d = Char("d", 0, 5, 100, 10, font)
    f = Char("f", 5, 8, 102, 7, font)
    k = Char("k", 9, 12, 102, 7, font)
    up = Char("2", 5, 8, 96, 7, font)
    line = Line([d, f, SPACE, k, up, d, d, d], page=1)
    assert latex([(c, line) for c in line.chars]) == "d_{fk}^{2}ddd"


def test_letters_drawn_one_by_one_are_words(tmp_path: Path) -> None:
    letters = "".join(
        f"BT /F 10 Tf {x} 50 Td ({c}) Tj ET "
        for x, c in [(20, "g"), (26, "a"), (32, "p"), (42, "i"), (45, "s")]
    )
    assert texts(draw(tmp_path / "a.pdf", letters)) == ["gap is"]


def test_an_index_does_not_make_a_word(tmp_path: Path) -> None:
    content = "BT /F 10 Tf 20 50 Td (W) Tj ET BT /F 7 Tf 29.5 48.5 Td (q) Tj ET"
    assert texts(draw(tmp_path / "a.pdf", content)) == []


def test_a_label_on_several_lines_is_one(tmp_path: Path) -> None:
    lines = "BT /F 10 Tf 40 60 Td (Scaled attention) Tj ET BT /F 10 Tf 60.5 48 Td (output) Tj ET "
    (label,) = read_figure(draw(tmp_path / "a.pdf", lines)).labels
    assert (label.text, label.lines) == ("Scaled attention output", 2)
    # A border between them makes them two.
    border = "0 0 0 RG 30 57 m 130 57 l S "
    assert texts(draw(tmp_path / "b.pdf", lines + border)) == ["Scaled attention", "output"]


def test_legend_entries_stay_apart(tmp_path: Path) -> None:
    content = (
        "BT /F 10 Tf 40 60 Td (Method) Tj ET BT /F 10 Tf 40 47 Td (Models) Tj ET "
        "1 0 0 RG 20 63 m 34 63 l S 0 0 1 RG 20 50 m 34 50 l S "
    )
    assert texts(draw(tmp_path / "a.pdf", content)) == ["Method", "Models"]


def test_a_label_has_the_room_of_the_filled_box_it_is_in(tmp_path: Path) -> None:
    content = "0.6 0.8 0.9 rg 20 30 160 40 re f 0 g BT /F 10 Tf 85 47 Td (Linear) Tj ET"
    ((before, after),) = read_figure(draw(tmp_path / "a.pdf", content)).rooms
    assert before > 50 and after > 50


@pytest.mark.parametrize(
    "text",
    ["<pad>", "</div>", "href=", "webarena.gitlab.com", "https://a", "gpt-3.5-turbo", "f()"],
)
def test_code_is_not_words(text: str) -> None:
    assert not is_words(text)


@pytest.mark.parametrize("text", ["Loss (max.)", "precision/recall", "p < alpha", "i.e. the"])
def test_words_with_signs_are_words(text: str) -> None:
    assert is_words(text)


needs_ocr = pytest.mark.skipif(not ocr.available(), reason="needs the full extra (OCR)")


@needs_ocr
def test_a_transparent_picture_is_on_white() -> None:
    image = Image.new("RGBA", (20, 10), (0, 0, 0, 0))
    assert ocr.on_paper(image).getpixel((5, 5)) == (255, 255, 255)


@needs_ocr
def test_painting_over_keeps_a_border_close_to_the_words() -> None:
    fill = (200, 230, 245)
    image = Image.new("RGB", (100, 40), "white")
    pen = ImageDraw.Draw(image)
    pen.rectangle((10, 5, 90, 30), fill=fill, outline="black", width=2)
    wanted = image.copy()
    for x in range(25, 75, 8):
        pen.rectangle((x, 12, x + 4, 24), fill="black")
    # The box reaches the border below.
    painted = ocr.clean(image, [(Box(24, 10, 76, 29), 18)])
    assert ImageChops.difference(painted, wanted).getbbox() is None
