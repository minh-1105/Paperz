"""Words in pictures, read by OCR: only with the `full` extra (RapidOCR on ONNX Runtime,
OpenCV), whose models ship inside the package, so nothing is downloaded.

`read` finds the labels of a picture: text read upright, and text turned a quarter
counter-clockwise (an axis title read bottom to top) from a second pass on the picture
turned the other way. Only English words above `MIN_SCORE` are kept, by the same is-words
rule as vector labels. `clean` paints them over with the background, so a translation can be
set there.

Boxes are in the picture's pixels, origin at the top left.
"""

from dataclasses import dataclass
from functools import cache
from typing import Any

from PIL import Image

from .chars import Box
from .figures import FoundLabel, Piece, labels

# Below this recognition score a reading is not trusted.
MIN_SCORE = 0.8
# A text box's height over its font size (ascenders and descenders).
LINE_HEIGHT = 1.1
# How far below the baseline it ends, in font sizes.
DESCENT = 0.2
# How far the painted-over area reaches past a box, in font sizes.
CLEAN_PAD = 0.2
# Colours this close (0–255, every channel) are the same.
SAME = 10
# At least this share of a label's box is its background when that is one colour.
PLAIN_SHARE = 0.45
# How far around the painted-over area drawings are followed, in font sizes.
WINDOW = 1.0
# A drawn piece with this share inside is a letter.
LETTER_SHARE = 0.7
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


def on_paper(image: Image.Image) -> Image.Image:
    """`image` in RGB as a page shows it: what is transparent is white. (Converting alone
    would show the colour stored there, which is mostly black.)"""
    if not image.has_transparency_data:
        return image.convert("RGB")
    layer = image.convert("RGBA")
    paper = Image.new("RGBA", layer.size, "white")
    paper.alpha_composite(layer)
    return paper.convert("RGB")


def _bgr(image: Image.Image) -> Any:
    import numpy as np  # pyright: ignore[reportMissingImports]

    return np.ascontiguousarray(np.asarray(on_paper(image))[:, :, ::-1])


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
    """The labels of `image` that are English words, one for each line, in reading order."""
    pieces: list[Piece] = []
    for r in readings(image):
        if not _english(r.text):
            continue
        b = r.box
        size = (b.height if r.rotation == 0 else b.width) / LINE_HEIGHT
        base = (b.bottom if r.rotation == 0 else b.x1) - DESCENT * size
        pieces.append(Piece(r.text, b, size, r.rotation, math=False, base=base))
    return labels(pieces, Box(0, 0, image.width, image.height), whole=True)


def _english(text: str) -> bool:
    letters = [c for c in text if c.isalpha()]
    return bool(letters) and sum(c.isascii() for c in letters) >= 0.9 * len(letters)


def clean(image: Image.Image, boxes: list[tuple[Box, float]]) -> Image.Image:
    """`image` without the text in each box. Each box comes with its font size, in pixels.

    On a plain background only the letters are painted over, with that background, so a
    border or an arrow that comes close stays. On a photo or a gradient the whole box is
    (and `CLEAN_PAD` font sizes around it), from what surrounds it."""
    import cv2  # pyright: ignore[reportMissingImports]
    import numpy as np  # pyright: ignore[reportMissingImports]

    array = _bgr(image)
    height, width = array.shape[:2]
    mask = np.zeros((height, width), dtype=np.uint8)

    def around(box: Box, pad: float) -> tuple[slice, slice]:
        return (
            slice(max(int(box.top - pad), 0), min(int(box.bottom + pad) + 1, height)),
            slice(max(int(box.x0 - pad), 0), min(int(box.x1 + pad) + 1, width)),
        )

    for box, size in boxes:
        padded = around(box, CLEAN_PAD * size)
        plain = _background(array[around(box, 0)])
        if plain is None:
            mask[padded] = 255
            continue
        # What is drawn on the background in a wider window, piece by piece: a letter is
        # mostly inside the box, a border or an arrow mostly outside.
        rows, columns = around(box, (CLEAN_PAD + WINDOW) * size)
        window = array[rows, columns]
        drawn = (_distance(window, plain) > SAME).astype(np.uint8)
        count, pieces = cv2.connectedComponents(drawn, connectivity=8)
        inside = np.zeros(drawn.shape, dtype=bool)
        inside[
            padded[0].start - rows.start : padded[0].stop - rows.start,
            padded[1].start - columns.start : padded[1].stop - columns.start,
        ] = True
        whole = np.bincount(pieces.ravel(), minlength=count)
        within = np.bincount(pieces[inside], minlength=count)
        letters = within >= LETTER_SHARE * np.maximum(whole, 1)
        letters[0] = False
        window[letters[pieces]] = plain
    if mask.any():
        array = cv2.inpaint(array, mask, 3, cv2.INPAINT_TELEA)
    return Image.fromarray(np.ascontiguousarray(array[:, :, ::-1]))


def _distance(array: Any, colour: Any) -> Any:
    """How far each pixel is from `colour`, by its most different channel."""
    import numpy as np  # pyright: ignore[reportMissingImports]

    return np.abs(array.astype(np.int16) - colour.astype(np.int16)).max(axis=2)


def _background(area: Any) -> Any | None:
    """The one colour behind the text of `area`, or `None` if there is not one."""
    import numpy as np  # pyright: ignore[reportMissingImports]

    if area.size == 0:
        return None
    pixels = area.reshape(-1, 3)
    colours, counts = np.unique(pixels // 8, axis=0, return_counts=True)
    common = (colours[counts.argmax()] * 8 + 4).astype(np.uint8)
    near = pixels[_distance(area, common).ravel() <= 2 * SAME]
    if len(near) < PLAIN_SHARE * len(pixels):
        return None
    return np.median(near, axis=0).astype(np.uint8)
