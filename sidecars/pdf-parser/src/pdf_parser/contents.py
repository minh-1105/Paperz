"""Finding the table of contents, whose entries look like headings and paragraphs."""

import re

from .layout import Line

TITLE = re.compile(r"^(table of )?contents$|^list of (figures|tables|algorithms)$", re.I)
LEADERS = re.compile(r"(?:\s?[.·•]){4,}\s*(?:\d{1,4}|[ivxl]{1,6})?$")
PAGE_NUMBER = re.compile(r"(?:^|\s)(?:\d{1,4}|[ivxl]{1,6})$")
# This many entries with dot leaders in a row are a table of contents without a title.
UNTITLED = 5
# An entry's title may take this many lines before the one with the page number.
WRAPPED = 2


def contents_lines(pages: list[list[Line]]) -> set[int]:
    """The `id`s of the lines of tables of contents, their titles included."""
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
    found: set[int] = set()
    index = 0
    while index < len(rows):
        titled = len(rows[index]) == 1 and TITLE.match(rows[index][0].text) is not None
        end = _end(rows, index + 1 if titled else index, titled)
        entries = end - index - titled
        if entries >= (2 if titled else UNTITLED):
            found.update(id(line) for row in rows[index:end] for line in row)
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
