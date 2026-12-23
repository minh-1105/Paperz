"""The Document schema as pydantic models.

The source of truth is `crates/core/src/schema.rs`; `tests/test_schema_conformance.py`
checks these models against the JSON Schema generated from it.
"""

from typing import Annotated, Literal

from pydantic import BaseModel, ConfigDict, Field

SCHEMA_VERSION = 4

PlaceholderKind = Literal["math_inline", "citation", "ref", "url", "code_inline", "format"]
SourceKind = Literal["arxiv_latex", "pdf_basic", "pdf_full", "jats"]
LabelKind = Literal["tikz", "vector", "raster"]
LabelAlign = Literal["left", "center", "right"]


class Model(BaseModel):
    model_config = ConfigDict(extra="forbid", populate_by_name=True)


class Source(Model):
    kind: SourceKind
    ref: str


class Paragraph(Model):
    type: Literal["paragraph"] = "paragraph"
    id: str
    text: str
    page: int | None = Field(default=None, ge=0)


class Equation(Model):
    type: Literal["equation"] = "equation"
    id: str
    latex: str
    page: int | None = Field(default=None, ge=0)


class LabelBox(Model):
    """A label's box in points, origin at the top left of the page (counted from 1)."""

    page: int = Field(ge=0)
    x0: float
    top: float
    x1: float
    bottom: float


class FigureLabel(Model):
    """Words drawn inside a figure or in a table's cell, translated as a unit of their own."""

    id: str
    text: str
    kind: LabelKind
    box: LabelBox | None = None
    size: float | None = None
    rotation: float | None = None
    align: LabelAlign | None = None


class Figure(Model):
    type: Literal["figure"] = "figure"
    id: str
    caption: str | None = None
    asset: str | None = None
    page: int | None = Field(default=None, ge=0)
    labels: list[FigureLabel] = []


class Table(Model):
    type: Literal["table"] = "table"
    id: str
    markdown: str
    caption: str | None = None
    page: int | None = Field(default=None, ge=0)
    labels: list[FigureLabel] = []


class Code(Model):
    type: Literal["code"] = "code"
    id: str
    lang: str | None = None
    text: str
    page: int | None = Field(default=None, ge=0)


Block = Annotated[Paragraph | Equation | Figure | Table | Code, Field(discriminator="type")]


class Section(Model):
    id: str
    heading: str
    level: int = Field(ge=0, le=255)
    blocks: list[Block] = []


class Placeholder(Model):
    kind: PlaceholderKind
    value: str


class Reference(Model):
    key: str
    text: str


class Document(Model):
    schema_version: int = SCHEMA_VERSION
    doc_id: str
    source: Source
    title: str
    authors: list[str] = []
    sections: list[Section] = []
    placeholders: dict[str, Placeholder] = {}
    references: list[Reference] = []
