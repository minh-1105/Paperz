"""The pydantic models and the generated JSON Schema must describe the same thing."""

import json
from typing import Any

import jsonschema

from pdf_parser import schema
from pdf_parser.document import Parsed

from .conftest import REPO

SCHEMA: dict[str, Any] = json.loads(
    (REPO / "schema/document.schema.json").read_text(encoding="utf-8")
)


def test_schema_version_matches_rust() -> None:
    rust = (REPO / "crates/core/src/schema.rs").read_text(encoding="utf-8")
    assert f"pub const SCHEMA_VERSION: u32 = {schema.SCHEMA_VERSION};" in rust


def test_models_have_the_same_fields() -> None:
    def rust(definition: dict[str, Any]) -> tuple[set[str], set[str]]:
        return set(definition["properties"]), set(definition["required"])

    def python(model: type[schema.Model], always: frozenset[str] = frozenset()) -> Any:
        fields = model.model_fields
        required = {name for name, field in fields.items() if field.is_required()}
        return set(fields), required | always

    defs = SCHEMA["$defs"]
    assert python(schema.Document, frozenset({"schema_version"})) == rust(SCHEMA)
    plain = (
        schema.Source,
        schema.Section,
        schema.Placeholder,
        schema.Reference,
        schema.FigureLabel,
        schema.LabelBox,
    )
    for model in plain:
        assert python(model) == rust(defs[model.__name__]), model.__name__
    blocks = {b["properties"]["type"]["const"]: b for b in defs["Block"]["oneOf"]}
    models = [schema.Paragraph, schema.Equation, schema.Figure, schema.Table, schema.Code]
    assert {m.__name__.lower() for m in models} == set(blocks)
    for model in models:
        assert python(model, frozenset({"type"})) == rust(blocks[model.__name__.lower()])


def test_a_parsed_document_is_valid(parsed: Parsed) -> None:
    jsonschema.validate(json.loads(parsed.document.model_dump_json()), SCHEMA)


def test_a_figure_with_labels_is_valid() -> None:
    figure = schema.Figure(
        id="s1.b1",
        labels=[
            schema.FigureLabel(
                id="s1.b1.l1",
                text="Training loss",
                kind="vector",
                box=schema.LabelBox(page=1, x0=10.5, top=20.0, x1=18.25, bottom=96.0),
                size=7.5,
                rotation=90.0,
                align="center",
            ),
            schema.FigureLabel(id="s1.b1.l2", text="Encoder", kind="tikz"),
        ],
    )
    doc = schema.Document(
        doc_id="sha256:x",
        source=schema.Source(kind="pdf_basic", ref="a.pdf"),
        title="T",
        sections=[schema.Section(id="s1", heading="", level=1, blocks=[figure])],
    )
    jsonschema.validate(json.loads(doc.model_dump_json()), SCHEMA)
