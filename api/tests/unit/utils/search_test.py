import pytest

from src.utils.search import normalize_search


@pytest.mark.parametrize(
    ("text", "expected"),
    [
        ("Ant-Man", "antman"),
        ("Chee'ilth", "cheeilth"),
        (" Doctor Doom ", "doctordoom"),
        ("- '", ""),
    ],
)
def test_normalize_search_keeps_only_letters_and_digits(text, expected):
    assert normalize_search(text) == expected
