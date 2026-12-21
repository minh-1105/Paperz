"""The stdio MCP server. Only JSON-RPC goes to stdout; logs go to stderr."""

import logging
import sys
from pathlib import Path
from typing import Annotated, Literal

import anyio.from_thread
import anyio.to_thread
import pypdfium2 as pdfium
from mcp.server import MCPServer
from mcp.server.mcpserver import Context
from mcp.server.mcpserver.exceptions import ToolError
from pydantic import Field

from . import PARSER, PARSER_VERSION, ocr, raster, schema
from .chars import Box
from .document import Parsed, ParseWarning, PdfError, parse
from .figures import read_figure
from .overlay import Drawn, Layout, Region, StripResult, strip

log = logging.getLogger(__name__)


class ParseResult(schema.Model):
    document: schema.Document
    warnings: list[ParseWarning]
    layout: Layout


class FileLabel(schema.Model):
    text: str
    box: schema.LabelBox
    """On page 1 of the figure file, in points from its top left."""
    size: float
    lines: int = Field(default=1, ge=1)
    """How many lines the label is written on."""
    drawn: Drawn


class FigureLabels(schema.Model):
    width: float
    """The figure's page size in points (a picture's at its own resolution)."""
    height: float
    kind: Literal["vector", "raster"]
    """`raster` for a picture, whose labels are read by OCR."""
    labels: list[FileLabel]


class Patch(schema.Model):
    """A piece of a page to write as a picture with a label painted over."""

    name: str = Field(pattern=r"^[A-Za-z0-9._-]+$")
    """The file name to write in `out_dir` (`.png` is added)."""
    page: int = Field(ge=1)
    x0: float
    top: float
    x1: float
    bottom: float
    label: schema.LabelBox
    """The label's box, inside the patch, on the same page."""
    size: float = Field(gt=0)


class Written(schema.Model):
    written: int


class Capabilities(schema.Model):
    parser: str
    version: str
    schema_version: int
    modes: list[Literal["basic"]]
    ocr: bool
    """Whether words in pictures can be read (the `full` extra is installed)."""


server = MCPServer("pdf-parser", version=PARSER_VERSION, log_level="WARNING")


@server.tool()
def capabilities() -> Capabilities:
    """The parser's version, the Document schema version it writes, and the modes it supports."""
    return Capabilities(
        parser=PARSER,
        version=PARSER_VERSION,
        schema_version=schema.SCHEMA_VERSION,
        modes=["basic"],
        ocr=ocr.available(),
    )


@server.tool()
async def parse_pdf(
    path: Annotated[str, Field(description="Absolute path of the PDF file.")],
    ctx: Context,
    mode: Annotated[
        Literal["basic"], Field(description="`basic` parses by rules, without ML models.")
    ] = "basic",
    assets_dir: Annotated[
        str | None,
        Field(
            description="Absolute path of a directory to write pictures of figures and display "
            "equations into. Files with the same names are replaced. Without it, figures have "
            "no picture and equations only their plain text."
        ),
    ] = None,
) -> ParseResult:
    """Parses a scientific paper into a structured Document (sections, paragraphs, figures,
    tables, references). Warnings say what could not be read well. Reports progress per page.
    """
    source = _absolute("path", path)
    assets = _absolute("assets_dir", assets_dir) if assets_dir is not None else None

    def on_progress(done: int, total: int) -> None:
        anyio.from_thread.run(ctx.report_progress, done, total)

    def run() -> Parsed:
        return parse(source, assets, on_progress)

    try:
        # In a thread, so that progress is sent while the parser works.
        parsed = await anyio.to_thread.run_sync(run)
    except PdfError as e:
        raise ToolError(str(e)) from e
    except OSError as e:
        raise ToolError(f"cannot write the pictures: {e.strerror}") from e
    log.info("parsed %d sections", len(parsed.document.sections))
    return ParseResult(document=parsed.document, warnings=parsed.warnings, layout=parsed.layout)


@server.tool()
async def strip_text(
    path: Annotated[str, Field(description="Absolute path of the PDF file.")],
    out_path: Annotated[str, Field(description="Absolute path to write the result to.")],
    regions: Annotated[
        list[Region],
        Field(description="Boxes to clear, as `parse_pdf` gives them in `layout`."),
    ],
) -> StripResult:
    """Writes a copy of the PDF without the text inside `regions`, so a translation can be set
    in its place. Pictures, drawings and other text stay.
    """
    source = _absolute("path", path)
    target = _absolute("out_path", out_path)

    def run() -> StripResult:
        return strip(source, target, regions)

    try:
        result = await anyio.to_thread.run_sync(run)
    except pdfium.PdfiumError as e:
        raise ToolError(f"{source.name} is not a readable PDF") from e
    except OSError as e:
        raise ToolError(f"cannot read or write the PDF: {e.strerror}") from e
    log.info("removed %d text objects from %d pages", result.removed, result.pages)
    return result


@server.tool()
async def figure_labels(
    path: Annotated[
        str, Field(description="Absolute path of the figure's file: PDF, PNG or JPEG.")
    ],
) -> FigureLabels:
    """The words drawn in a figure kept in a file of its own (an included figure of a LaTeX
    paper): each label's text, box, font size, rotation, alignment and the free room beside
    it, on a PDF's first page. A picture's words are read by OCR when `capabilities` says
    `ocr`, otherwise it has none. Numbers, ticks, math and code-like names are left out.
    """
    source = _absolute("path", path)
    picture = raster.is_image(source)

    def run() -> FigureLabels:
        found = raster.read_image(source) if picture else read_figure(source)
        out = []
        for label, (before, after) in zip(found.labels, found.rooms, strict=True):
            box = label.box
            out.append(
                FileLabel(
                    text=label.text,
                    box=schema.LabelBox(
                        page=1,
                        x0=round(box.x0, 2),
                        top=round(box.top, 2),
                        x1=round(box.x1, 2),
                        bottom=round(box.bottom, 2),
                    ),
                    size=label.size,
                    lines=label.lines,
                    drawn=Drawn(
                        rotation=label.rotation,
                        align=label.align,
                        before=before,
                        after=after,
                    ),
                )
            )
        return FigureLabels(
            width=found.width,
            height=found.height,
            kind="raster" if picture else "vector",
            labels=out,
        )

    try:
        return await anyio.to_thread.run_sync(run)
    except pdfium.PdfiumError as e:
        raise ToolError(f"{source.name} is not a readable PDF") from e
    except OSError as e:
        raise ToolError(f"cannot read {source.name}: {e.strerror or e}") from e


@server.tool()
async def clean_image(
    path: Annotated[str, Field(description="Absolute path of a PNG or JPEG figure.")],
    out_path: Annotated[str, Field(description="Absolute path of the PNG to write.")],
    regions: Annotated[
        list[Region],
        Field(description="Label boxes to paint over, as `figure_labels` gives them."),
    ],
) -> Written:
    """Writes a copy of a picture with the words inside `regions` painted over with their
    surroundings, so translations can be set there. Needs `ocr` (see `capabilities`).
    """
    source = _absolute("path", path)
    target = _absolute("out_path", out_path)
    if not ocr.available():
        raise ToolError("painting over pictures needs the full parser (OCR)")

    def run() -> Written:
        boxes = [(Box(r.x0, r.top, r.x1, r.bottom), r.size) for r in regions]
        raster.clean_image(source, target, boxes)
        return Written(written=1)

    try:
        return await anyio.to_thread.run_sync(run)
    except OSError as e:
        raise ToolError(f"cannot read or write the picture: {e.strerror or e}") from e


@server.tool()
async def raster_patches(
    path: Annotated[str, Field(description="Absolute path of the PDF file.")],
    out_dir: Annotated[str, Field(description="Absolute path of the folder to write into.")],
    patches: Annotated[list[Patch], Field(description="The pieces of pages to write.")],
) -> Written:
    """Writes each patch, a piece of a page around a label read by OCR, as `<name>.png` with
    the label painted over with its surroundings, to set the translation on. Needs `ocr`.
    """
    source = _absolute("path", path)
    target = _absolute("out_dir", out_dir)
    if not ocr.available():
        raise ToolError("painting over pictures needs the full parser (OCR)")

    def run() -> Written:
        pdf = pdfium.PdfDocument(source.read_bytes())
        try:
            for patch in patches:
                if patch.page > len(pdf):
                    continue
                label = patch.label
                raster.page_patch(
                    pdf,
                    patch.page,
                    Box(patch.x0, patch.top, patch.x1, patch.bottom),
                    Box(label.x0, label.top, label.x1, label.bottom),
                    patch.size,
                    target / f"{patch.name}.png",
                )
        finally:
            pdf.close()
        return Written(written=len(patches))

    try:
        return await anyio.to_thread.run_sync(run)
    except pdfium.PdfiumError as e:
        raise ToolError(f"{source.name} is not a readable PDF") from e
    except OSError as e:
        raise ToolError(f"cannot read the PDF or write a patch: {e.strerror or e}") from e


def _absolute(name: str, value: str) -> Path:
    path = Path(value)
    if not path.is_absolute():
        raise ToolError(f"{name} must be an absolute path")
    return path


def main() -> None:
    logging.basicConfig(stream=sys.stderr, level=logging.WARNING)
    server.run("stdio")


if __name__ == "__main__":
    main()
