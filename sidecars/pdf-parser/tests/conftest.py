from pathlib import Path

import pytest

from pdf_parser.document import Parsed, parse

REPO = Path(__file__).resolve().parents[3]
TWO_COLUMN = REPO / "tests/fixtures/pdf/synthetic-two-column/main.pdf"


@pytest.fixture(scope="session")
def assets(tmp_path_factory: pytest.TempPathFactory) -> Path:
    return tmp_path_factory.mktemp("assets")


@pytest.fixture(scope="session")
def parsed(assets: Path) -> Parsed:
    return parse(TWO_COLUMN, assets)
