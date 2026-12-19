"""Words in pictures, read by OCR: only with the `full` extra (RapidOCR on ONNX Runtime,
OpenCV), whose models ship inside the package, so nothing is downloaded.

`read` finds the labels of a picture: text read upright, and text turned a quarter
counter-clockwise (an axis title read bottom to top) from a second pass on the picture
turned the other way. Only English words above `MIN_SCORE` are kept, by the same is-words
rule as vector labels. `clean` paints the boxes over with the picture's surroundings
(OpenCV `inpaint`), so a translation can be set there.

Boxes are in the picture's pixels, origin at the top left.
"""

from dataclasses import dataclass
from functools import cache
from typing import Any

from PIL import Image

from .chars import Box
from .figures import FoundLabel, _aligned, is_words

# Below this recognition score a reading is not trusted.
MIN_SCORE = 0.8
# A text box's height over its font size (ascenders and descenders).
LINE_HEIGHT = 1.1
# How far the painted-over area reaches past a box, in font sizes.
CLEAN_PAD = 0.2
# A reading this much taller than wide is upright text read across, which is noise.
TALL = 1.2


@dataclass(frozen=True, slots=True)
class Reading:
    text: str
    box: Box
    score: float
    rotation: int


def available() -> bool:
    """Whether the `full` extra is installed."""
    try:
        import cv2  # noqa: F401  # pyright: ignore[reportMissingImports]
        import rapidocr_onnxruntime  # noqa: F401  # pyright: ignore[reportMissingImports]
    except ImportError:
        return False
    return True


@cache
def _engine() -> Any:
    from rapidocr_onnxruntime import RapidOCR  # pyright: ignore[reportMissingImports]

    return RapidOCR()


def _bgr(image: Image.Image) -> Any:
    import numpy as np  # pyright: ignore[reportMissingImports]

    return np.ascontiguousarray(np.asarray(image.convert("RGB"))[:, :, ::-1])


def _readings(array: Any) -> list[tuple[list[list[float]], str, float]]:
    result, _ = _engine()(array)
    return list(result or [])


def readings(image: Image.Image) -> list[Reading]:
    """What OCR reads in `image`, upright and turned, before any filter but the score."""
    import numpy as np  # pyright: ignore[reportMissingImports]

    array = _bgr(image)
    height = array.shape[0]
    out: list[Reading] = []
    for points, text, score in _readings(array):
        xs = [p[0] for p in points]
        ys = [p[1] for p in points]
        box = Box(min(xs), min(ys), max(xs), max(ys))
        if float(score) < MIN_SCORE or (box.height > TALL * box.width and len(text) > 1):
            continue
        out.append(Reading(text.strip(), box, float(score), 0))
    # Turned a quarter clockwise, text read bottom to top is upright.
    turned = np.ascontiguousarray(np.rot90(array, k=-1))
    for points, text, score in _readings(turned):
        xs = [p[0] for p in points]
        ys = [p[1] for p in points]
        if float(score) < MIN_SCORE or max(xs) - min(xs) < TALL * (max(ys) - min(ys)):
            continue
        # Back to the picture: x = y', y = height - 1 - x'.
        box = Box(min(ys), height - 1 - max(xs), max(ys), height - 1 - min(xs))
        out.append(Reading(text.strip(), box, float(score), 90))
    return out


def read(image: Image.Image) -> list[FoundLabel]:
    """The labels of `image` that are English words, in reading order."""
    found: list[FoundLabel] = []
    for r in readings(image):
        if not _english(r.text) or not is_words(r.text):
            continue
        across = r.box.height if r.rotation == 0 else r.box.width
        found.append(
            FoundLabel(
                text=r.text,
                box=r.box,
                size=round(across / LINE_HEIGHT, 2),
                rotation=r.rotation,
                align="center",
                in_form=False,
            )
        )
    found.sort(key=lambda f: (f.rotation, round(f.box.bottom), f.box.x0))
    return _aligned(found)


def _english(text: str) -> bool:
    letters = [c for c in text if c.isalpha()]
    return bool(letters) and sum(c.isascii() for c in letters) >= 0.9 * len(letters)


def clean(image: Image.Image, boxes: list[tuple[Box, float]]) -> Image.Image:
    """`image` with each box (and `CLEAN_PAD` font sizes around it) painted over with what
    surrounds it. Each box comes with its font size, in pixels."""
    import cv2  # pyright: ignore[reportMissingImports]
    import numpy as np  # pyright: ignore[reportMissingImports]

    array = _bgr(image)
    height, width = array.shape[:2]
    mask = np.zeros((height, width), dtype=np.uint8)
    for box, size in boxes:
        pad = CLEAN_PAD * size
        x0 = max(int(box.x0 - pad), 0)
        y0 = max(int(box.top - pad), 0)
        x1 = min(int(box.x1 + pad) + 1, width)
        y1 = min(int(box.bottom + pad) + 1, height)
        mask[y0:y1, x0:x1] = 255
    painted = cv2.inpaint(array, mask, 3, cv2.INPAINT_TELEA)
    return Image.fromarray(np.ascontiguousarray(painted[:, :, ::-1]))
