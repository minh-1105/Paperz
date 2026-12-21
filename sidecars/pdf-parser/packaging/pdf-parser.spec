"""PyInstaller's recipe for the `pdf-parser` the app ships: a folder with the program, OCR
included (the `full` extra). Run by `cargo run -p xtask -- build-sidecar`.

A folder and not one file: that would unpack itself, 230 MB, at every start.
"""

import sys
from importlib.metadata import distributions
from pathlib import Path

# Not used here; building without OCR must fail rather than ship an app that cannot read
# pictures.
import cv2  # noqa: F401
import rapidocr_onnxruntime  # noqa: F401
from PyInstaller.utils.hooks import collect_all, collect_data_files

HERE = Path(SPECPATH)  # noqa: F821

# Only there to build.
BUILD_ONLY = {"altgraph", "pefile", "pyinstaller", "pyinstaller-hooks-contrib", "setuptools"}


def licenses() -> list[tuple[str, str]]:
    """The license files of Python and of every package, for `licenses/<package>/`."""
    found = [(str(HERE / "THIRD-PARTY.txt"), "licenses")]
    python = Path(sys.base_prefix) / "LICENSE.txt"
    if python.is_file():
        found.append((str(python), "licenses/python"))
    for package in distributions():
        if package.name.lower() in BUILD_ONLY:
            continue
        for file in package.files or []:
            named = any(k in file.name.upper() for k in ("LICEN", "COPYING", "NOTICE"))
            if file.suffix not in (".py", ".pyc") and (named or "licenses" in file.parts[:-1]):
                parent = "_".join(file.parts[1:-1]) if len(file.parts) > 2 else ""
                target = Path("licenses", package.name, parent)
                found.append((str(package.locate_file(file)), str(target)))
    return found


datas, binaries, hidden = [], [], []
# pypdfium2 loads its PDFium library at run time.
for name in ("pypdfium2", "pypdfium2_raw"):
    more_datas, more_binaries, more_hidden = collect_all(name)
    datas += more_datas
    binaries += more_binaries
    hidden += more_hidden
# The OCR models and their settings.
datas += collect_data_files("rapidocr_onnxruntime")
datas += licenses()

analysis = Analysis(  # noqa: F821
    [str(HERE / "entry.py")], datas=datas, binaries=binaries, hiddenimports=hidden
)
# OpenCV's video support, which nothing here uses: 30 MB, and FFmpeg is LGPL.
analysis.binaries = [b for b in analysis.binaries if "videoio_ffmpeg" not in b[0]]
program = EXE(  # noqa: F821
    PYZ(analysis.pure),  # noqa: F821
    analysis.scripts,
    exclude_binaries=True,
    name="pdf-parser",
    console=True,
)
COLLECT(program, analysis.binaries, analysis.datas, name="pdf-parser")  # noqa: F821
