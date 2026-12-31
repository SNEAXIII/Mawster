"""Refresh apirs/.sqlx from a running dev or test database; fail when it is not all staged.

Never stages by itself: pre-commit could then lose the unstaged work it put aside.
Without a database it does nothing: the offline clippy hook then fails if a query is missing.
"""

import socket
import subprocess
import sys
from pathlib import Path

APIRS = Path(__file__).resolve().parent.parent / "apirs"
# postgres-dev, then postgres-test (compose-dev.yaml).
PORTS = (5402, 5403)


def is_open(port: int) -> bool:
    try:
        with socket.create_connection(("127.0.0.1", port), timeout=1):
            return True
    except OSError:
        return False


def prepare(port: int) -> subprocess.CompletedProcess[str]:
    url = f"postgres://user:password@localhost:{port}/mawster_rs"
    command = ["cargo", "sqlx", "prepare", "--database-url", url]
    return subprocess.run(command, cwd=APIRS, capture_output=True, text=True, check=False)


def unstaged() -> list[str]:
    """Cache files that differ from the index, new ones included."""
    command = ["git", "status", "--porcelain", "--untracked-files=all", "."]
    status = subprocess.run(
        command, cwd=APIRS / ".sqlx", capture_output=True, text=True, check=True
    )
    # Second column: the working tree against the index.
    return [line for line in status.stdout.splitlines() if line[1] != " "]


def main() -> int:
    ports = [port for port in PORTS if is_open(port)]
    if not ports:
        print("no database on 5402 or 5403: .sqlx left as it is")
        return 0
    for port in ports:
        result = prepare(port)
        if result.returncode == 0:
            break
    else:
        print(result.stderr)
        print("sqlx prepare failed: run `make migrate`, or `make tools` if sqlx-cli is missing")
        return 1
    if unstaged():
        print("the query cache changed, add it to the commit: git add apirs/.sqlx")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
