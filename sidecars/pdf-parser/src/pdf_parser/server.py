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

from . import PARSER, PARSER_VERSION, schema
from .document import Parsed, ParseWarning, PdfError, parse
from .overlay import Layout, Region, StripResult, strip

log = logging.getLogger(__name__)


class ParseResult(schema.Model):
    document: schema.Document
    warnings: list[ParseWarning]
    layout: Layout


class Capabilities(schema.Model):
    parser: str
    version: str
    schema_version: int
    modes: list[Literal["basic"]]


server = MCPServer("pdf-parser", version=PARSER_VERSION, log_level="WARNING")


@server.tool()
def capabilities() -> Capabilities:
    """The parser's version, the Document schema version it writes, and the modes it supports."""
    return Capabilities(
        parser=PARSER,
        version=PARSER_VERSION,
        schema_version=schema.SCHEMA_VERSION,
        modes=["basic"],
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
