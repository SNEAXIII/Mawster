"""The vision test fakes, read and driven over HTTP: they live inside apirs, not this process."""

import uuid

from httpx import Client

from tests.utils.utils_client import RUST_API_URL

PNG_BYTES = b"\x89PNG\r\n\x1a\n" + b"0" * 64


def _client() -> Client:
    return Client(base_url=RUST_API_URL)


class RemoteStorage:
    """`FakeStorage` of the test module, backed by apirs' in-memory storage."""

    @property
    def objects(self) -> dict[str, str]:
        with _client() as client:
            return client.get("/dev/vision/objects").raise_for_status().json()

    def browser_put(self, key: str, data: bytes = PNG_BYTES, content_type: str = "image/png"):
        with _client() as client:
            client.put(
                "/dev/vision/objects",
                params={"key": key},
                content=data,
                headers={"Content-Type": content_type},
            ).raise_for_status()


class _Published(list):
    def clear(self) -> None:
        with _client() as client:
            client.delete("/dev/vision/published").raise_for_status()
        super().clear()


class RemotePublisher:
    """`FakePublisher` of the test module, backed by apirs' recording publisher."""

    @property
    def published(self) -> _Published:
        with _client() as client:
            rows = client.get("/dev/vision/published").raise_for_status().json()
        for row in rows:
            row["job_id"] = uuid.UUID(row["job_id"])
            row["import_id"] = uuid.UUID(row["import_id"])
        return _Published(rows)

    @property
    def fail_next(self) -> bool:
        return False

    @fail_next.setter
    def fail_next(self, value: bool) -> None:
        if value:
            with _client() as client:
                client.post("/dev/vision/fail-next").raise_for_status()


def reset_remote_vision() -> tuple[RemoteStorage, RemotePublisher]:
    with _client() as client:
        client.post("/dev/vision/reset").raise_for_status()
    return RemoteStorage(), RemotePublisher()
