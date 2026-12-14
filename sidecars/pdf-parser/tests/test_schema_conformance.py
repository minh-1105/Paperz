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
    for model in (schema.Source, schema.Section, schema.Placeholder, schema.Reference):
        assert python(model) == rust(defs[model.__name__]), model.__name__
    blocks = {b["properties"]["type"]["const"]: b for b in defs["Block"]["oneOf"]}
    models = [schema.Paragraph, schema.Equation, schema.Figure, schema.Table, schema.Code]
    assert {m.__name__.lower() for m in models} == set(blocks)
    for model in models:
        assert python(model, frozenset({"type"})) == rust(blocks[model.__name__.lower()])


def test_a_parsed_document_is_valid(parsed: Parsed) -> None:
    jsonschema.validate(json.loads(parsed.document.model_dump_json()), SCHEMA)
