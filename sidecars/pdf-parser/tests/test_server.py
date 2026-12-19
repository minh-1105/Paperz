"""The MCP server: in process, and as the program the app starts."""

import asyncio
import sys
from pathlib import Path

import pytest
from mcp import Client
from mcp.client.stdio import StdioServerParameters, stdio_client
from mcp.types import CallToolResult, TextContent

from pdf_parser import PARSER_VERSION, ocr, schema
from pdf_parser.server import server

from .conftest import TWO_COLUMN


def call(name: str, arguments: dict[str, object]) -> CallToolResult:
    async def run() -> CallToolResult:
        async with Client(server) as client:
            return await client.call_tool(name, arguments)

    return asyncio.run(run())


def error(result: CallToolResult) -> str:
    assert result.is_error
    assert isinstance(result.content[0], TextContent)
    return result.content[0].text


def test_capabilities_name_the_parser_and_its_modes() -> None:
    assert call("capabilities", {}).structured_content == {
        "parser": "pdf_basic",
        "version": PARSER_VERSION,
        "schema_version": schema.SCHEMA_VERSION,
        "modes": ["basic"],
        "ocr": ocr.available(),
    }


def test_parse_pdf_returns_the_document_and_writes_pictures(tmp_path: Path) -> None:
    result = call("parse_pdf", {"path": str(TWO_COLUMN), "assets_dir": str(tmp_path)})
    assert not result.is_error
    assert result.structured_content is not None
    document = schema.Document.model_validate(result.structured_content["document"])
    assert document.title == "Linear-Time Attention for Long Documents"
    assert result.structured_content["warnings"] == []
    assert sorted(p.name for p in tmp_path.iterdir()) == ["equation-1.png", "figure-1.png"]
    assert result.structured_content["layout"]["units"]


def test_strip_text_writes_a_copy_without_the_text(tmp_path: Path) -> None:
    region = {"page": 1, "x0": 0, "top": 0, "x1": 1000, "bottom": 1000, "size": 10, "lines": 1}
    out = tmp_path / "out.pdf"
    result = call(
        "strip_text", {"path": str(TWO_COLUMN), "out_path": str(out), "regions": [region]}
    )
    assert not result.is_error, result
    assert result.structured_content is not None
    assert result.structured_content["removed"] > 0
    assert out.is_file()


def test_figure_labels_reads_a_figure_file() -> None:
    figure = TWO_COLUMN.parents[1] / "synthetic-figure/figure.pdf"
    result = call("figure_labels", {"path": str(figure)})
    assert not result.is_error, result
    found = result.structured_content
    assert found is not None
    assert found["width"] > 100 and found["height"] > 100
    texts = [label["text"] for label in found["labels"]]
    assert texts == ["Training loss", "Our method", "Baseline", "Epoch", "Loss value"]
    loss = found["labels"][4]
    assert loss["box"]["page"] == 1
    assert loss["drawn"]["rotation"] == 90
    # A figure file's text is on its page, not in a form.
    assert not any(label["drawn"]["in_form"] for label in found["labels"])
    epoch = found["labels"][3]
    assert 0 <= epoch["box"]["x0"] < epoch["box"]["x1"] <= found["width"]
    assert epoch["drawn"]["before"] > 30


def test_figure_labels_of_an_unreadable_file_is_a_tool_error(tmp_path: Path) -> None:
    broken = tmp_path / "broken.pdf"
    broken.write_bytes(b"no pdf")
    assert "not a readable PDF" in error(call("figure_labels", {"path": str(broken)}))


def test_progress_is_sent_for_each_page() -> None:
    seen: list[tuple[float, float | None]] = []

    async def on_progress(progress: float, total: float | None, message: str | None) -> None:
        seen.append((progress, total))

    async def run() -> None:
        async with Client(server) as client:
            await client.call_tool(
                "parse_pdf", {"path": str(TWO_COLUMN)}, progress_callback=on_progress
            )

    asyncio.run(run())
    assert seen == [(1, 2), (2, 2)]


def test_an_unreadable_file_is_a_tool_error(tmp_path: Path) -> None:
    broken = tmp_path / "broken.pdf"
    broken.write_bytes(b"no pdf")
    assert "broken.pdf is not a readable PDF" in error(call("parse_pdf", {"path": str(broken)}))


@pytest.mark.parametrize("field", ["path", "assets_dir"])
def test_paths_must_be_absolute(field: str) -> None:
    """The server's working directory is not the caller's."""
    arguments: dict[str, object] = {"path": str(TWO_COLUMN), field: "relative"}
    assert f"{field} must be an absolute path" in error(call("parse_pdf", arguments))


def test_only_the_basic_mode_is_available() -> None:
    assert call("parse_pdf", {"path": str(TWO_COLUMN), "mode": "full"}).is_error


def test_the_program_speaks_mcp_over_stdio() -> None:
    async def run() -> CallToolResult:
        parameters = StdioServerParameters(command=sys.executable, args=["-m", "pdf_parser.server"])
        async with Client(stdio_client(parameters)) as client:
            return await client.call_tool("parse_pdf", {"path": str(TWO_COLUMN)})

    result = asyncio.run(run())
    assert not result.is_error
    assert result.structured_content is not None
    assert result.structured_content["document"]["source"]["ref"] == "main.pdf"
