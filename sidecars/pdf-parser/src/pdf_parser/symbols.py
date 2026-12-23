"""What the characters of mathematics fonts are, when the PDF does not say.

TeX's symbol fonts have their own codes, and PDFium gives the code itself for a font without a
Unicode table: the sum sign of `CMEX10` reads as `P`. The tables follow the fonts' encodings
(OMX for the extensible symbols, OMS for the others).
"""

import re

EXTENSIBLE_FONT = re.compile(r"^(CMEX|LMMathExt|LMEX|TXEX|PXEX|TeX_CM_Maths_Ext)", re.I)
SYMBOL_FONT = re.compile(r"^(CMB?SY|LMMathSym|LMSY|TXSYS?\d*$|PXSYS?\d*$|TeX_CM_Maths_Sym)", re.I)
# The symbol font of some publishers: as OMS, with the usual signs moved.
PUBLISHER_FONT = re.compile(r"^(AdvP4C4E74|TeX_CM_Maths_Sym)", re.I)
BLACKBOARD_FONT = re.compile(r"^(MSBM|TXSYB|PXSYB|DSROM|BBM)", re.I)

ITALIC_FONT = re.compile(r"^(CMMIB?|LMMathItalic|LMMI|LMMIB)\d", re.I)

_BRACKETS = "()[]⌊⌋⌈⌉{}⟨⟩"
EXTENSIBLE = {
    **dict(enumerate(_BRACKETS + "|∥/\\")),
    **dict(enumerate("()", 0x10)),
    **dict(enumerate(_BRACKETS + "/\\", 0x12)),
    **dict(enumerate(_BRACKETS + "/\\/\\", 0x20)),
    **dict(enumerate("⟨⟩", 0x44)),
    **{0x4A: "⨀", 0x4B: "⨀", 0x4C: "⨁", 0x4D: "⨁", 0x4E: "⨂", 0x4F: "⨂"},
    **dict(enumerate("∑∏∫⋃⋂", 0x50)),
    **dict(enumerate("∑∏∫⋃⋂", 0x58)),
    **dict(enumerate("[]⌊⌋⌈⌉{}", 0x68)),
    **dict.fromkeys(range(0x62, 0x65), "ˆ"),
    **dict.fromkeys(range(0x65, 0x68), "˜"),
    **dict.fromkeys(range(0x70, 0x75), "√"),
}
SYMBOLS = {
    **dict(enumerate("−·×∗÷⋄±∓⊕⊖⊗⊘⊙")),
    **dict(enumerate("≍≡⊆⊇≤≥⪯⪰∼≈⊂⊃≪≫≺≻←→", 0x10)),
    **{0x30: "′", 0x31: "∞", 0x32: "∈", 0x33: "∋", 0x38: "∀", 0x39: "∃", 0x3A: "¬", 0x3B: "∅"},
    **{0x3F: "⊥", 0x5B: "∪", 0x5C: "∩", 0x5E: "∧", 0x5F: "∨"},
    **dict(enumerate("⌊⌋⌈⌉{}⟨⟩|∥", 0x62)),
    0x70: "√",
}
# The codes at which OML has no letter of its own name.
ITALIC = {
    **dict(enumerate("ΓΔΘΛΞΠΣΥΦΨΩαβγδϵζηθικλμνξπρστυϕχ")),
    **dict(enumerate("ωεϑϖϱςφ", 0x21)),
    **{0x3A: ".", 0x3B: ",", 0x3D: "/", 0x3F: "⋆", 0x40: "∂", 0x60: "ℓ"},
}
# The italics of that publisher have the slash at the code of `=`.
PUBLISHER_ITALIC = re.compile(r"^Adv(?!P4C4E).*\.I$")
# Its font of large symbols: a root, and the pieces of the bar over what is under it.
PUBLISHER_ROOT = re.compile(r"^AdvP4C4E46")
PUBLISHER = {0xBC: "=", 0xBD: "[", 0xF0: "(", 0xFE: "+", 0xDE: ")"}


def symbol(code: int, font: str) -> str | None:
    """The character `code` stands for in the mathematics font `font`; `None` if the code can
    be read as Unicode."""
    if EXTENSIBLE_FONT.match(font):
        return EXTENSIBLE.get(code)
    if ITALIC_FONT.match(font):
        return ITALIC.get(code)
    if PUBLISHER_ITALIC.match(font):
        return "/" if code == ord("=") else None
    if PUBLISHER_ROOT.match(font):
        return "√" if code == 0x70 else None
    if PUBLISHER_FONT.match(font) and code in PUBLISHER:
        return PUBLISHER[code]
    if SYMBOL_FONT.match(font) or PUBLISHER_FONT.match(font):
        return SYMBOLS.get(code)
    return None


def hangs(text: str, font: str) -> bool:
    """Whether the glyph hangs from its origin instead of standing on it."""
    return (EXTENSIBLE_FONT.match(font) is not None and text not in "ˆ˜") or (
        text == "√" and (SYMBOL_FONT.match(font) or PUBLISHER_ROOT.match(font)) is not None
    )


def draws_bar(code: int, font: str) -> bool:
    """Whether the glyph is a piece of the bar of a root."""
    return code in (0x66, 0x69, 0xFB03) and PUBLISHER_ROOT.match(font) is not None
