"""The Document schema as pydantic models.

The source of truth is `crates/core/src/schema.rs`; `tests/test_schema_conformance.py`
checks these models against the JSON Schema generated from it.
"""

from typing import Annotated, Literal

from pydantic import BaseModel, ConfigDict, Field

SCHEMA_VERSION = 2

PlaceholderKind = Literal["math_inline", "citation", "ref", "url", "code_inline", "format"]
SourceKind = Literal["arxiv_latex", "pdf_basic", "pdf_full", "jats"]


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


class Figure(Model):
    type: Literal["figure"] = "figure"
    id: str
    caption: str | None = None
    asset: str | None = None
    page: int | None = Field(default=None, ge=0)


class Table(Model):
    type: Literal["table"] = "table"
    id: str
    markdown: str
    caption: str | None = None
    page: int | None = Field(default=None, ge=0)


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
