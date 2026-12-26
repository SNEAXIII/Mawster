import re

from sqlalchemy import ColumnElement, func, or_

_NON_ALPHANUMERIC = "[^a-z0-9]"


def normalize_search(text: str) -> str:
    """Lowercase and keep only a-z and 0-9, so "antman" finds "Ant-Man"."""
    return re.sub(_NON_ALPHANUMERIC, "", text.lower())


def _search_key(column: ColumnElement[str]) -> ColumnElement[str]:
    return func.regexp_replace(func.lower(column), _NON_ALPHANUMERIC, "", "g")


def matches_search(term: str, *columns: ColumnElement[str]) -> ColumnElement[bool] | None:
    """Match `term` in any column, ignoring case, spaces and punctuation; None when it has no letter."""
    key = normalize_search(term)
    if not key:
        return None
    # The key holds only a-z0-9, so it carries no LIKE wildcard to escape.
    return or_(*(_search_key(column).like(f"%{key}%") for column in columns))
