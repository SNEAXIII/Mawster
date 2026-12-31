from collections.abc import Iterator
from pathlib import Path

import pytest
import pytest_asyncio

from tests.utils.utils_apirs import run_apirs
from tests.utils.utils_db import Session, reset_test_db


def pytest_collection_modifyitems(items: list[pytest.Item]) -> None:
    # Discord is mocked by patching Python: nothing reaches the Rust process.
    auth_dir = Path(__file__).parent / "endpoints" / "auth"
    skip = pytest.mark.skip(reason="Discord mock is Python-only")
    for item in items:
        if auth_dir in item.path.parents:
            item.add_marker(skip)


@pytest.fixture(scope="session", autouse=True)
def apirs_server() -> Iterator[None]:
    with run_apirs():
        yield


@pytest.fixture(autouse=True)
def reset_db(apirs_server: None) -> None:
    reset_test_db()


@pytest_asyncio.fixture(scope="function")
async def session():
    async with Session() as session:
        yield session
