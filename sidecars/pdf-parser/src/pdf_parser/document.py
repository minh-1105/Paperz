"""From a PDF to a Document: the `basic` mode, by rules and without ML models.

What the rules cannot read is kept as a picture or reported as a warning. Display
equations become pictures, because their LaTeX cannot be recovered this way.
"""

import hashlib
import re
from collections import Counter
from collections.abc import Callable
from dataclasses import dataclass, replace
from pathlib import Path
from statistics import median
from typing import Literal

import pypdfium2 as pdfium

from . import PARSER, raster, schema
from .cells import stand_alone
from .chars import BAD, BOLD_FONT, Page, read_page
from .contents import Entry, contents_entries
from .figures import labels, pieces, with_room
from .floats import Float, Footnote, Item, Metrics, markdown, take_floats
from .formulas import join_formulas, leading
from .headings import (
    ALGORITHM,
    KNOWN,
    NUMBERED,
    REFERENCES,
    caption_label,
    heading,
    number_of,
)
from .inline import Inline, Vocabulary
from .layout import Line, order_lines, running_lines, split_lines
from .names import names_in
from .overlay import ContentsEntry, Drawn, Layout, PageSize, Region, UnitLayout, regions
from .runs import text_runs

MAX_PAGES = 500
PICTURE_SCALE = 200 / 72  # 200 dpi
MAX_PICTURE_PIXELS = 4000

SYMBOL_BULLET = re.compile(r"^[•·▪◦‣∙]\s*")
BULLET = re.compile(r"^([•·▪◦‣∙*–-]|\(?(?:\d{1,2}|[a-z]|[ivx]{1,4})[.)])\s+")
REFERENCE_NUMBER = re.compile(r"^(?:\[(\d{1,3})\]|(\d{1,3})\.)\s+")
RUN_IN_ABSTRACT = re.compile(r"^abstract\s*[.:—–-]+\s*", re.I)
SENTENCE_END = re.compile(r"[.:?!][\"”’)\]]*$")

WarningCode = Literal[
    "garbled_text", "many_formulas", "missing_pictures", "empty_tables", "too_many_pages"
]
Progress = Callable[[int, int], None]


class PdfError(Exception):
    """A file that cannot be parsed. The message is for the user."""


class ParseWarning(schema.Model):
    code: WarningCode
    message: str


@dataclass(slots=True)
class Parsed:
    document: schema.Document
    warnings: list[ParseWarning]
    layout: Layout


def parse(path: Path, assets: Path | None, on_progress: Progress | None = None) -> Parsed:
    """Parses `path`. Pictures are written into `assets`, or left out if it is `None`.

    `on_progress(done, total)` is called after each page.
    """
    try:
        data = path.read_bytes()
    except OSError as e:
        raise PdfError(f"cannot read {path.name}: {e.strerror}") from e
    try:
        pdf = pdfium.PdfDocument(data)
    except pdfium.PdfiumError as e:
        raise PdfError(
            f"{path.name} is not a readable PDF (damaged, or protected by a password)"
        ) from e
    try:
        # The same as `paperz_core::cache::hash_fields(&[bytes])`.
        digest = hashlib.sha256(len(data).to_bytes(8, "little") + data).hexdigest()
        parser = _Parser(pdf, f"sha256:{digest}", path.name, assets, on_progress, data)
        try:
            return parser.run()
        finally:
            parser.close()
    finally:
        pdf.close()


class _Parser:
    def __init__(
        self,
        pdf: pdfium.PdfDocument,
        doc_id: str,
        name: str,
        assets: Path | None,
        on_progress: Progress | None,
        data: bytes,
    ) -> None:
        self.pdf = pdf
        self.data = data
        self.scratch: pdfium.PdfDocument | None = None
        self.doc_id = doc_id
        self.name = name
        self.assets = assets
        self.on_progress = on_progress
        self.pages: list[Page] = []
        self.sections: list[schema.Section] = []
        self.warnings: list[ParseWarning] = []
        self.pictures = Counter[str]()
        self.missing_pictures = 0
        self.units: list[UnitLayout] = []

    def close(self) -> None:
        if self.scratch is not None:
            self.scratch.close()

    def run(self) -> Parsed:
        flow = self._read()
        lines = [line for page_lines in flow for line in page_lines]
        _regular_text(lines)
        self.body = _measure(lines)
        running = running_lines(flow, [page.height for page in self.pages])
        texts = [[line for line in page_lines if id(line) not in running] for page_lines in flow]
        # The headings it lists are read where they stand.
        entries_listed = contents_entries(texts)
        listed = {id(line) for entry in entries_listed for line in entry.lines}
        texts = [[line for line in page_lines if id(line) not in listed] for page_lines in texts]

        title, authors = self._front_matter(texts[0])
        items: list[Item] = []
        for page, page_lines in zip(self.pages, texts, strict=True):
            items += take_floats(page, page_lines, self.body)
        items, reference_lines = self._split_references(items)
        numbered, entries = _references(reference_lines)
        keys = {key for key, _ in entries} if numbered else set[str]()
        self.inline = Inline(Vocabulary(lines), keys)
        self._build(items)
        self._check_quality(lines)
        document = schema.Document(
            doc_id=self.doc_id,
            source=schema.Source(kind=PARSER, ref=self.name),
            title=self.inline.plain(title),
            authors=authors,
            sections=self.sections,
            placeholders=self.inline.placeholders,
            references=[
                schema.Reference(key=key, text=self.inline.plain(entry)) for key, entry in entries
            ],
        )
        layout = Layout(
            pages=[PageSize(width=page.width, height=page.height) for page in self.pages],
            units=self.units,
            contents=[self._contents(entry) for entry in entries_listed],
        )
        return Parsed(document, self.warnings, layout)

    def _contents(self, entry: Entry) -> ContentsEntry:
        listed = {_plain(s.heading): f"{s.id}.h" for s in reversed(self.sections) if s.heading}
        for block in (b for s in self.sections for b in s.blocks):
            if isinstance(block, schema.Figure | schema.Table) and block.caption:
                listed.setdefault(_plain(block.caption), block.id)
        region = regions(entry.lines)[0]
        right = max(line.box.x1 for line in entry.lines)
        return ContentsEntry(
            region=region.model_copy(update={"x1": round(right, 2), "indent": 0}),
            text=entry.text,
            unit=None if entry.title else listed.get(_plain(entry.text)),
            number=entry.number,
            start=round(entry.start, 2),
            page=entry.page,
            dots=entry.dots,
            title=entry.title,
        )

    def _warn(self, code: WarningCode, message: str) -> None:
        self.warnings.append(ParseWarning(code=code, message=message))

    def _read(self) -> list[list[Line]]:
        total = min(len(self.pdf), MAX_PAGES)
        if len(self.pdf) > MAX_PAGES:
            self._warn(
                "too_many_pages", f"only the first {MAX_PAGES} of {len(self.pdf)} pages were read"
            )
        flow: list[list[Line]] = []
        column = 0
        for index in range(total):
            source = self.pdf[index]
            page = read_page(source, index + 1)
            source.close()
            self.pages.append(page)
            lines = order_lines(page, join_formulas(page, split_lines(page)), column)
            column = max((line.column for line in lines), default=column) + 1
            flow.append(lines)
            if self.on_progress:
                self.on_progress(index + 1, total)
        if sum(len(page.chars) for page in self.pages) < 50 * total:
            raise PdfError(
                f"{self.name} has no text: it is probably a scan, which basic mode cannot read"
            )
        return flow

    def _front_matter(self, lines: list[Line]) -> tuple[list[Line], list[str]]:
        """Takes the title and everything up to the abstract out of the first page."""
        height = self.pages[0].height
        top = [x for x in lines if x.box.top < 0.6 * height and len(x.text) > 3]
        largest = max((x.size for x in top), default=0)
        if largest < 1.1 * self.body.size:
            return [], []
        start = next(i for i, x in enumerate(lines) if x.size == largest)
        end = start
        while end < len(lines) and lines[end].size >= 0.97 * largest:
            end += 1
        title = lines[start:end]
        stop = end
        for i in range(end, len(lines)):
            found = heading(lines[i], self.body.size)
            # Authors can be set like an unnumbered heading.
            sure = found and (KNOWN.match(found[0]) or NUMBERED.match(lines[i].text))
            if sure or lines[i].text.lower().startswith("abstract"):
                stop = i
                break
        authors = names_in(lines[end:stop])
        # What little stands above the title is a running head or a notice, not the paper.
        del lines[0 if start < 6 else start : stop]
        return title, authors

    def _split_references(self, items: list[Item]) -> tuple[list[Item], list[Line]]:
        headings = [
            (i, found[0])
            for i, item in enumerate(items)
            if isinstance(item, Line) and (found := heading(item, self.body.size))
        ]
        start = next((i for i, text in headings if REFERENCES.match(text)), None)
        if start is None:
            return items, []
        end = next((i for i, _ in headings if i > start), len(items))
        inside = items[start + 1 : end]
        entries = [item for item in inside if isinstance(item, Line)]
        others = [item for item in inside if not isinstance(item, Line)]
        return [*items[:start], *others, *items[end:]], entries

    # ----- sections and blocks -----

    def _build(self, items: list[Item]) -> None:
        paragraph: list[Line] = []
        pending: list[Float | Footnote] = []

        def close() -> None:
            if paragraph:
                self._add_text(paragraph)
                paragraph.clear()
            for item in pending:
                if isinstance(item, Footnote):
                    self._add_notes(item)
                else:
                    self._add_float(item)
            pending.clear()

        index = 0
        while index < len(items):
            item = items[index]
            index += 1
            if not isinstance(item, Line):
                # An equation belongs between its paragraphs. Other floats and footnotes
                # wait for the end of the paragraph, which may go on after them.
                if isinstance(item, Float) and item.kind == "equation":
                    close()
                    self._add_float(item)
                else:
                    pending.append(item)
                continue
            found = heading(item, self.body.size)
            if found:
                text, level = found
                more = self._heading_lines(item, items[index:])
                index += len(more)
                if more:
                    text = f"{text} {self.inline.plain(more)}"
                quote = _is_quote(item, text)
                if not (quote and paragraph and self._goes_on(paragraph[-1], items[index:])):
                    close()
                if quote:
                    pending.append(Footnote([item, *more]))
                    if not paragraph:
                        close()
                    continue
                self._start_section(re.sub(r"\s+", " ", text), level)
                self._place(f"{self.sections[-1].id}.h", [item, *more], number_of(item))
                continue
            run_in = RUN_IN_ABSTRACT.match(item.text)
            if run_in and not self.sections:
                close()
                self._start_section("Abstract", 1)
                if not item.drop_start(run_in.end()):
                    continue
            if paragraph and not self._continues(paragraph, item):
                small = _small_print(item, paragraph[-1], items[index:])
                if small and self._goes_on(paragraph[-1], items[index + len(small) - 1 :]):
                    pending.append(Footnote(small, several=True))
                    index += len(small) - 1
                    continue
                if not (pending and self._goes_on(paragraph[-1], [item])):
                    close()
            paragraph.append(item)
        close()

    def _add_notes(self, notes: Footnote) -> None:
        """Adds the paragraphs of a footnote or of the margin."""
        paragraph: list[Line] = []
        for line in notes.lines:
            if (line.aside or notes.several) and paragraph and not self._continues(paragraph, line):
                self._add_text(paragraph)
                paragraph = []
            paragraph.append(line)
        self._add_text(paragraph)

    def _goes_on(self, last: Line, items: list[Item]) -> bool:
        """Whether the sentence `last` leaves open goes on with the next line of `items`."""
        line = next((x for x in items if isinstance(x, Line)), None)
        return (
            line is not None
            and not SENTENCE_END.search(last.text)
            and line.text[0].islower()
            and abs(line.size - last.size) < 0.07 * last.size
            and last.box.x1 > last.right - 3 * last.size
            and line.box.x0 < line.left + 0.7 * line.size
        )

    @staticmethod
    def _heading_lines(first: Line, items: list[Item]) -> list[Line]:
        """The further lines of a long heading."""
        lines: list[Line] = []
        last = first
        for item in items:
            if (
                not isinstance(item, Line)
                or item.column != first.column
                or item.size != first.size
                or (item.share("bold") > 0.9) != (first.share("bold") > 0.9)
                or (item.share("italic") > 0.6) != (first.share("italic") > 0.6)
                or not 0 < item.base - last.base < 1.5 * first.size
                or NUMBERED.match(item.text)
            ):
                break
            lines.append(item)
            last = item
        return lines

    def _continues(self, paragraph: list[Line], line: Line) -> bool:
        last = paragraph[-1]
        size = self.body.size
        if abs(line.size - last.size) > 0.07 * last.size:
            return False
        if (line.share("mono") > 0.9) != (last.share("mono") > 0.9):
            return False
        if BULLET.match(line.text):
            # `1.` or `(a)` can also be in the middle of a sentence that was wrapped.
            sure = not line.text[0].isalnum() and line.text[0] not in "(-–"
            # `..., the bias, u. For several designs`
            letter = re.match(r"[a-z]\. [A-Z]", line.text) is not None
            listed = last.text[-1] in ";," and not letter
            if sure or listed or SENTENCE_END.search(last.text):
                return False
        if line.column != last.column:
            if line.box.x0 > line.left + 0.7 * size:
                return False
            full = last.box.x1 > last.right - 0.1 * size
            return full or not SENTENCE_END.search(last.text)
        step = line.base - last.base
        room = min(leading([last, line]), 1.8) * self.body.leading * line.size / size
        if not -0.5 * size < step < 1.35 * room:
            return False
        indent = (line.box.x0 - line.left) - (last.box.x0 - last.left)
        if BULLET.match(paragraph[0].text):
            return indent > -0.7 * size
        if indent > 0.7 * size:
            return False
        # Back to the margin only after the indented first line of a paragraph.
        return indent > -0.7 * size or len(paragraph) == 1

    def _start_section(self, text: str, level: int) -> None:
        section_id = f"s{len(self.sections) + 1}"
        self.sections.append(schema.Section(id=section_id, heading=text, level=level, blocks=[]))

    def _next_id(self) -> str:
        if not self.sections:
            self._start_section("", 1)
        section = self.sections[-1]
        return f"{section.id}.b{len(section.blocks) + 1}"

    def _add(self, block: schema.Block) -> None:
        self.sections[-1].blocks.append(block)

    def _add_text(self, lines: list[Line]) -> None:
        page = lines[0].page
        if len(lines) > 1 and all(line.share("mono") > 0.8 for line in lines):
            left = min(line.box.x0 for line in lines)
            rows = [
                " " * round((line.box.x0 - left) / (0.525 * line.size)) + line.text
                for line in lines
            ]
            self._add(schema.Code(id=self._next_id(), text="\n".join(rows), page=page))
            return
        symbol = SYMBOL_BULLET.match(lines[0].text)
        if symbol and not lines[0].drop_start(symbol.end()):
            lines = lines[1:]
        text = self.inline.text(lines)
        if text:
            block_id = self._next_id()
            # The bullet may share a text object with the item, so it is written again.
            self._place(block_id, lines, symbol[0].strip() if symbol else None)
            self._add(schema.Paragraph(id=block_id, text=text, page=page))

    def _place(self, unit_id: str, lines: list[Line], label: str | None = None) -> None:
        if lines:
            self.units.append(UnitLayout(id=unit_id, regions=regions(lines), label=label))

    def _add_float(self, item: Float) -> None:
        block_id = self._next_id()
        page = item.page
        if item.caption and item.kind != "equation":
            # Before `_caption` takes the label off the first line.
            label = item.caption[0].text[: _label_length(item.caption[0])].strip() or None
            self._place(block_id, list(item.caption), label)
        caption = self._caption(item.caption)
        if item.kind == "table":
            rows = markdown(item.rows)
            labels = self._cell_labels(block_id, item)
            self._add(
                schema.Table(id=block_id, markdown=rows, caption=caption, page=page, labels=labels)
            )
            return
        asset = self._picture(item)
        if item.kind == "equation" and asset is None:
            plain = re.sub(r"[\\{}%#&$_^~]", " ", item.text)
            self._add(schema.Equation(id=block_id, latex=f"\\text{{{plain}}}", page=page))
            return
        if item.algorithm:
            labels = self._cell_labels(block_id, item)
        else:
            labels = self._figure_labels(block_id, item) if item.kind == "figure" else []
        self._add(
            schema.Figure(id=block_id, caption=caption, asset=asset, page=page, labels=labels)
        )

    def _cell_labels(self, block_id: str, item: Float) -> list[schema.FigureLabel]:
        """The words of a table or an algorithm, each placed in the layout as a unit."""
        if not item.cells:
            return []
        page = self.pdf[item.page - 1]
        try:
            found = text_runs(page)
        finally:
            page.close()
        out: list[schema.FigureLabel] = []
        for cell in item.cells:
            if not stand_alone(cell, found):
                continue
            label_id = f"{block_id}.l{len(out) + 1}"
            region = regions(cell.lines)[0]
            region = region.model_copy(
                update={"x0": round(cell.box.x0, 2), "x1": round(cell.box.x1, 2), "indent": 0}
            )
            out.append(
                schema.FigureLabel(
                    id=label_id,
                    text=self.inline.text(cell.lines),
                    kind="vector",
                    box=schema.LabelBox(
                        page=item.page,
                        x0=region.x0,
                        top=region.top,
                        x1=region.x1,
                        bottom=region.bottom,
                    ),
                    size=region.size,
                    align=cell.align,
                )
            )
            drawn = Drawn(align=cell.align, before=cell.before, after=cell.after, in_line=True)
            self.units.append(UnitLayout(id=label_id, regions=[region], drawn=drawn))
        return out

    def _figure_labels(self, figure_id: str, item: Float) -> list[schema.FigureLabel]:
        """The words drawn inside the figure, each placed in the layout as a unit."""
        region = item.picture
        if region is None:
            return []
        page = self.pdf[item.page - 1]
        try:
            found = labels(pieces(page), region)
        finally:
            page.close()
        kind: schema.LabelKind = "vector"
        if found:
            if self.scratch is None:
                # A second copy: the free-room check takes the text off its page in memory.
                self.scratch = pdfium.PdfDocument(self.data)
            found, rooms = with_room(self.scratch, item.page, region, found)
        else:
            # No text in the figure: a picture, whose words only OCR can read.
            found, rooms = raster.read_region(self.pdf, item.page, region)
            kind = "raster"
        if not found:
            return []
        out: list[schema.FigureLabel] = []
        for n, (label, (before, after)) in enumerate(zip(found, rooms, strict=True), 1):
            label_id = f"{figure_id}.l{n}"
            box = label.box
            out.append(
                schema.FigureLabel(
                    id=label_id,
                    text=label.text,
                    kind=kind,
                    box=schema.LabelBox(
                        page=item.page,
                        x0=round(box.x0, 2),
                        top=round(box.top, 2),
                        x1=round(box.x1, 2),
                        bottom=round(box.bottom, 2),
                    ),
                    size=label.size,
                    rotation=label.rotation,
                    align=label.align,
                )
            )
            region_of = Region(
                page=item.page,
                x0=round(box.x0, 2),
                top=round(box.top, 2),
                x1=round(box.x1, 2),
                bottom=round(box.bottom, 2),
                size=label.size,
                lines=label.lines,
            )
            drawn = Drawn(
                rotation=label.rotation,
                align=label.align,
                before=before,
                after=after,
            )
            self.units.append(UnitLayout(id=label_id, regions=[region_of], drawn=drawn))
        return out

    def _caption(self, lines: list[Line]) -> str | None:
        """The caption without `Figure 1:`, as for papers imported from LaTeX."""
        if not lines:
            return None
        length = _label_length(lines[0])
        if length and not lines[0].drop_start(length):
            lines = lines[1:]
        return self.inline.text(lines) or None

    def _picture(self, item: Float) -> str | None:
        """Writes the picture of a figure or an equation and returns its file name."""
        if item.picture is None:
            self.missing_pictures += 1
            return None
        if self.assets is None:
            return None
        page = self.pages[item.page - 1]
        margin = 2.0
        left = max(item.picture.x0 - margin, 0)
        top = max(item.picture.top - margin, 0)
        right = min(item.picture.x1 + margin, page.width)
        bottom = min(item.picture.bottom + margin, page.height)
        if min(right - left, bottom - top) < 2:
            self.missing_pictures += 1
            return None
        scale = min(PICTURE_SCALE, MAX_PICTURE_PIXELS / max(right - left, bottom - top))
        self.pictures[item.kind] += 1
        name = f"{item.kind}-{self.pictures[item.kind]}.png"
        source = self.pdf[item.page - 1]
        crop = (left, page.height - bottom, page.width - right, top)
        # pypdfium2 annotates `scale` as `int`, but takes any number.
        bitmap = source.render(scale=scale, crop=crop)  # pyright: ignore[reportArgumentType]
        image = bitmap.to_pil()
        self.assets.mkdir(parents=True, exist_ok=True)
        image.save(self.assets / name, optimize=True)
        source.close()
        return name

    def _check_quality(self, lines: list[Line]) -> None:
        """Reports what suggests parsing again with a better mode."""
        total = sum(len(line.chars) for line in lines)
        bad = sum(c.text == BAD for line in lines for c in line.chars)
        if bad > 0.005 * total:
            self._warn("garbled_text", f"{bad} characters could not be read")
        blocks = [b for s in self.sections for b in s.blocks]
        equations = self.pictures["equation"] + sum(isinstance(b, schema.Equation) for b in blocks)
        formulas = self.inline.counts["math_inline"]
        if equations > 20 or formulas > 25 * len(self.pages):
            self._warn(
                "many_formulas",
                f"{equations} display equations were kept as pictures and {formulas} inline "
                "formulas were approximated",
            )
        if self.missing_pictures:
            self._warn(
                "missing_pictures", f"no picture was found for {self.missing_pictures} figures"
            )
        empty = sum(isinstance(b, schema.Table) and not b.markdown for b in blocks)
        if empty:
            self._warn("empty_tables", f"the rows of {empty} tables were not recognized")


def _plain(text: str) -> str:
    """`text` for comparing: letters and digits only."""
    return re.sub(r"[\W_]+", "", text).casefold()


def _label_length(line: Line) -> int:
    """How many characters `Figure 1:` or `Algorithm 1` takes at the start of a caption."""
    found = caption_label(line)
    if found:
        return found[1]
    algorithm = ALGORITHM.match(line.text)
    return algorithm.end() if algorithm else 0


def _is_quote(line: Line, text: str) -> bool:
    """A sentence of the paper repeated in large type between its lines."""
    return (
        NUMBERED.match(line.text) is None
        and re.search(r"[.!]”?$", text) is not None
        and len(text.split()) > 5
    )


def _small_print(first: Line, last: Line, items: list[Item]) -> list[Line]:
    """`first` and the lines after it, if they are a note in small type under the column that
    ends with `last`."""
    if first.column != last.column or first.size > 0.9 * last.size:
        return []
    lines = [first]
    for item in items:
        if not isinstance(item, Line) or item.column != first.column:
            break
        if item.size > 0.9 * last.size:
            return []
        lines.append(item)
    return lines


def _regular_text(lines: list[Line]) -> None:
    """The font of the running text is not bold, whatever its name says (`Medium`)."""
    fonts = Counter(c.font for line in lines for c in line.glyphs)
    main = fonts.most_common(1)[0][0]
    weight = BOLD_FONT.search(main)
    if weight is None:
        return
    name = main[: weight.end()]
    for line in lines:
        for i, c in enumerate(line.chars):
            if c.font.startswith(name):
                font = c.font.replace(weight[0], "-Book", 1)
                line.chars[i] = replace(c, font=font)


def _measure(lines: list[Line]) -> Metrics:
    sizes = Counter[float]()
    for line in lines:
        sizes[line.size] += len(line.chars)
    size = sizes.most_common(1)[0][0]
    steps = [
        b.base - a.base
        for a, b in zip(lines, lines[1:], strict=False)
        if a.column == b.column and a.size == b.size == size
    ]
    steps = [s for s in steps if 0.9 * size < s < 2.5 * size]
    return Metrics(size, median(steps) if steps else 1.2 * size)


def _references(lines: list[Line]) -> tuple[bool, list[tuple[str, list[Line]]]]:
    """Whether the entries are numbered, and each entry's key and lines."""
    marks = sum(REFERENCE_NUMBER.match(line.text) is not None for line in lines)
    numbered = marks > 0 and marks >= len(lines) // 12
    margins: dict[int, float] = {}
    for line in lines:
        margins[line.column] = min(margins.get(line.column, line.box.x0), line.box.x0)
    entries: list[tuple[str, list[Line]]] = []
    previous: Line | None = None
    for line in lines:
        match = REFERENCE_NUMBER.match(line.text) if numbered else None
        if numbered:
            starts = match is not None
        else:
            # Entries hang: their first line starts at the margin.
            starts = line.box.x0 < margins[line.column] + 2 and (
                previous is None
                or previous.box.x0 > margins[previous.column] + 2
                or (line.column == previous.column and line.base - previous.base > 1.35 * line.size)
                or SENTENCE_END.search(previous.text) is not None
            )
        previous = line
        if starts or not entries:
            key = (match[1] or match[2]) if match else f"ref{len(entries) + 1}"
            entries.append((key, []))
            if match and not line.drop_start(match.end()):
                continue
        entries[-1][1].append(line)
    return numbered, entries
