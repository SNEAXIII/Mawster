import uuid

import pytest

from src.storage.base import import_prefix, result_key, screen_key

IMPORT_ID = uuid.UUID("11111111-1111-1111-1111-111111111111")
JOB_ID = uuid.UUID("22222222-2222-2222-2222-222222222222")


@pytest.mark.parametrize(
    ("content_type", "extension"),
    [("image/png", "png"), ("image/jpeg", "jpg"), ("image/webp", "webp")],
)
def test_screen_key_carries_the_real_format(content_type: str, extension: str):
    assert screen_key(IMPORT_ID, JOB_ID, content_type) == (
        "imports/11111111-1111-1111-1111-111111111111/"
        f"22222222-2222-2222-2222-222222222222/screen.{extension}"
    )


def test_result_key_layout():
    assert result_key(IMPORT_ID, JOB_ID) == (
        "imports/11111111-1111-1111-1111-111111111111/"
        "22222222-2222-2222-2222-222222222222/result.json"
    )


def test_import_prefix_layout():
    assert import_prefix(IMPORT_ID) == "imports/11111111-1111-1111-1111-111111111111/"


def test_import_prefix_is_a_prefix_of_its_keys():
    assert screen_key(IMPORT_ID, JOB_ID, "image/png").startswith(import_prefix(IMPORT_ID))
    assert result_key(IMPORT_ID, JOB_ID).startswith(import_prefix(IMPORT_ID))
