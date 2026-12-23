import os
from collections.abc import AsyncGenerator, Sequence

import psycopg
from sqlalchemy import event
from sqlalchemy.ext.asyncio import async_sessionmaker, create_async_engine
from sqlmodel import SQLModel
from sqlmodel.ext.asyncio.session import AsyncSession

IS_ECHO = False
IS_ECHO_ASYNC = False

# The suite targets apirs: fixtures write into its database, whose schema its sqlx migrations own.
DB_URL = os.environ.get("RUST_DB_URL", "postgres://user:password@localhost:5403/mawster_rs")
_SA_URL = DB_URL.replace("postgres://", "postgresql+psycopg://", 1)

# Old name kept: a dozen tests import it.
sqlite_async_engine = create_async_engine(_SA_URL, echo=IS_ECHO_ASYNC)


@event.listens_for(sqlite_async_engine.sync_engine, "connect")
def _skip_foreign_keys(dbapi_connection, _record) -> None:
    # Fixtures insert in any order, as SQLite never enforced foreign keys; apirs still does.
    cursor = dbapi_connection.cursor()
    cursor.execute("SET session_replication_role = replica")
    cursor.close()


Session = async_sessionmaker(
    bind=sqlite_async_engine,
    class_=AsyncSession,
    expire_on_commit=False,
)


def reset_test_db():
    """Empty every apirs table before a test."""
    with psycopg.connect(DB_URL, autocommit=True) as conn:
        tables = conn.execute(
            "SELECT quote_ident(tablename) FROM pg_tables"
            " WHERE schemaname = 'public' AND tablename <> '_sqlx_migrations'"
        ).fetchall()
        if tables:
            conn.execute(f"TRUNCATE {', '.join(t for (t,) in tables)} CASCADE")


async def get_test_session() -> AsyncGenerator[AsyncSession]:
    async with Session() as session:
        yield session


async def load_objects(objects: Sequence[SQLModel]) -> None:
    async with AsyncSession(
        sqlite_async_engine,
        expire_on_commit=False,
    ) as session:
        for _object in objects:
            session.add(_object)
        await session.commit()
