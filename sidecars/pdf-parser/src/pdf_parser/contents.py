"""Finding the table of contents, whose entries look like headings and paragraphs."""

import re
from dataclasses import dataclass

from .layout import Line

TITLE = re.compile(r"^(table of )?contents$|^list of (figures|tables|algorithms)$", re.I)
LEADERS = re.compile(r"(?:\s?[.·•]){4,}\s*(?:\d{1,4}|[ivxl]{1,6})?$")
PAGE_NUMBER = re.compile(r"(?:^|\s)(?:\d{1,4}|[ivxl]{1,6})$")
# This many entries with dot leaders in a row are a table of contents without a title.
UNTITLED = 5
# An entry's title may take this many lines before the one with the page number.
WRAPPED = 2
END = re.compile(r"(?P<dots>(?:\s?[.·•]){2,})?\s*(?P<page>\d{1,4}|[ivxl]{1,6})?$")
NUMBER = re.compile(
    r"^(?:(?:Appendix|Chapter|Part)\s+)?(?:\d{1,2}|[A-Z]|[IVX]{1,5})(?:\.\d{1,2})*\.?\s+"
)


@dataclass(slots=True)
class Entry:
    """A line of a table of contents, or its title."""

    lines: list[Line]
    text: str
    """What it lists, without its number, the dots and the page."""
    number: str | None = None
    start: float = 0
    """How far the text starts right of the number."""
    page: str | None = None
    dots: bool = False
    title: bool = False


def contents_entries(pages: list[list[Line]]) -> list[Entry]:
    """The entries of tables of contents, their titles included."""
    rows: list[list[Line]] = []
    for lines in pages:
        for line in lines:
            last = rows[-1][-1] if rows else None
            if (
                last is not None
                and last.page == line.page
                and last.column == line.column
                and abs(last.base - line.base) < 0.3 * line.size
            ):
                rows[-1].append(line)
            else:
                rows.append([line])
    found: list[Entry] = []
    index = 0
    while index < len(rows):
        titled = len(rows[index]) == 1 and TITLE.match(rows[index][0].text) is not None
        end = _end(rows, index + 1 if titled else index, titled)
        entries = end - index - titled
        if entries >= (2 if titled else UNTITLED):
            if titled:
                found.append(Entry(rows[index], rows[index][0].text, title=True))
            lines: list[Line] = []
            for row in rows[index + titled : end]:
                if len(row) == 1 and TITLE.match(row[0].text):  # The next list.
                    found.append(Entry(row, row[0].text, title=True))
                    continue
                lines += row
                if _is_entry(row, titled):
                    found.append(_entry(lines))
                    lines = []
            index = end
        else:
            index += 1
    return found


def _end(rows: list[list[Line]], start: int, titled: bool) -> int:
    """Where the entries that start at `start` end."""
    end = start
    while end < len(rows):
        ahead = range(end, min(end + WRAPPED + 1, len(rows)))
        entry = next((i for i in ahead if _is_entry(rows[i], titled)), None)
        if entry is None or (entry > end and not titled):
            break
        end = entry + 1
    return end


def _entry(lines: list[Line]) -> Entry:
    text = " ".join(line.text for line in lines)
    end = END.search(text)
    title = text[: end.start()] if end else text
    number = NUMBER.match(title)
    start = 0.0
    if number:
        title = title[number.end() :]
        first = lines[0]
        # The title may be a piece of its own, away from the number.
        rest = first.chars[number.end() :] or lines[1].chars
        start = max(rest[0].x0 - first.box.x0, 0)
    return Entry(
        lines,
        title.strip(),
        number=number[0].strip() if number else None,
        start=start,
        page=end["page"] if end else None,
        dots=bool(end and end["dots"]),
    )


def _is_entry(row: list[Line], titled: bool) -> bool:
    text = " ".join(line.text for line in row)
    if LEADERS.search(text):
        return True
    # Without dots: the page number stands at the right edge, away from the title.
    return (
        titled
        and len(row) > 1
        and PAGE_NUMBER.search(row[-1].text) is not None
        and row[-1].box.x1 > row[-1].right - 3
        and len(row[-1].text) < 6
    )
