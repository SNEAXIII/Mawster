"""One apirs process and one database per pytest worker, so that the suite runs in parallel."""

import os
import subprocess
import time
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path

import httpx
import psycopg

APIRS = Path(__file__).resolve().parents[3] / "apirs"
_WORKER = os.environ.get("PYTEST_XDIST_WORKER", "gw0")
_PORT = 8020 + int(_WORKER.removeprefix("gw"))

# Migrated by `make integ`, and only ever copied.
_TEMPLATE_URL = os.environ.get("RUST_DB_URL", "postgres://user:password@localhost:5403/mawster_rs")
_SERVER_URL, _TEMPLATE = _TEMPLATE_URL.rsplit("/", 1)
_DATABASE = f"{_TEMPLATE}_{_WORKER}"

DB_URL = f"{_SERVER_URL}/{_DATABASE}"
API_URL = f"http://127.0.0.1:{_PORT}"


def _drop_database() -> None:
    with psycopg.connect(f"{_SERVER_URL}/postgres", autocommit=True) as conn:
        conn.execute(f'DROP DATABASE IF EXISTS "{_DATABASE}" WITH (FORCE)')


def _create_database() -> None:
    _drop_database()
    with psycopg.connect(f"{_SERVER_URL}/postgres", autocommit=True) as conn:
        conn.execute(f'CREATE DATABASE "{_DATABASE}" TEMPLATE "{_TEMPLATE}"')
        # Nothing here must survive a crash.
        conn.execute(f'ALTER DATABASE "{_DATABASE}" SET synchronous_commit = off')


def _wait_until_up(server: subprocess.Popen, log: Path) -> None:
    for _ in range(100):
        if server.poll() is not None:
            break
        try:
            httpx.get(API_URL)
        except httpx.TransportError:
            time.sleep(0.1)
        else:
            return
    msg = f"apirs did not start, see {log}"
    raise RuntimeError(msg)


@contextmanager
def run_apirs() -> Iterator[None]:
    """Serve this worker's database until the end of the session."""
    binary = APIRS / "target" / "debug" / ("mawster-api.exe" if os.name == "nt" else "mawster-api")
    if not binary.exists():
        msg = "apirs is not built: run `make integ` from apirs/"
        raise RuntimeError(msg)
    _create_database()
    log = APIRS / "target" / "integ" / f"{_WORKER}.log"
    log.parent.mkdir(exist_ok=True)
    env = {
        **os.environ,
        "ENV": "dev",
        "DATABASE_URL": DB_URL,
        "BIND_ADDR": f"127.0.0.1:{_PORT}",
        "NO_COLOR": "1",
    }
    with log.open("wb") as output:
        server = subprocess.Popen(  # noqa: S603 -- our own binary
            [binary], cwd=APIRS, env=env, stdout=output, stderr=output
        )
        try:
            _wait_until_up(server, log)
            yield
        finally:
            server.terminate()
            server.wait(timeout=10)
            _drop_database()
